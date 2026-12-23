//! What happens to a route besides messages: a stop, a crash in the middle of a turn, and a chat that was quiet for long.

use std::collections::HashSet;

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    changes::{Candidate, Change, is_running, iso},
    entry_of, is_child, persist,
    save::candidate,
    store_of,
};
use crate::gateway::{
    busy::Step,
    commands::step::except,
    delivery::{objects::shown, owner::is_store_failure},
    python::{is_true, number, parse},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_lifecycle:_now", |call| async {
        Live::name(call, "gateway.session_lifecycle:datetime.now")
            .part_of("", ())
            .await
    }),
    flow!("gateway.session_lifecycle:_new_session_id", |call| async {
        let now = Live::argument(call, "now");
        let new = own(&now, "new_session_id");
        new.call_named::<Value>("", [&now], json!({"hex_len": 8}))
            .await
    }),
    flow!("gateway.session_lifecycle:_iso", |call| async {
        iso(Live::optional(call, "dt").as_ref()).await
    }),
    flow!(
        "gateway.session_lifecycle:_parse_iso",
        |call, value: Value| async {
            if !is_true(&value) {
                return Ok(None);
            }
            let read = Live::name(call, "gateway.session_lifecycle:datetime.fromisoformat");
            match read.make("", [value]).await {
                Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => {
                    Ok(None)
                }
                read => read,
            }
        }
    ),
    plain!(
        "gateway.session_lifecycle:is_delegate_child_row",
        &[],
        |call, row: Map<String, Value>| {
            let config = config_of(row.get("model_config"));
            let is_child = config.get("_delegate_from").is_some_and(is_true)
                || row
                    .get("created_source")
                    .is_some_and(|source| source == "subagent");
            is_child && !is_taken(&config)
        }
    ),
    plain!(
        "gateway.session_lifecycle:chat_owned",
        &[],
        |call, config: Map<String, Value>| is_taken(&config)
    ),
    plain!(
        "gateway.session_lifecycle:crash_turn_max_age",
        &["$env:HERMES_AGENT_TIMEOUT"],
        |call| {
            let limit: Option<String> = call.need("$env:HERMES_AGENT_TIMEOUT").unwrap_or_default();
            let limit = limit.filter(|limit| !limit.is_empty());
            let limit = limit.map_or(1800.0, |limit| number(&json!(limit)).unwrap_or(1800.0));
            if !limit.is_finite() {
                return None;
            }
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a time in seconds is small"
            )]
            let twice = (limit.max(1.0) * 2.0) as i64;
            twice.max(60 * 60)
        }
    ),
    plain!(
        "gateway.session_lifecycle:auto_continue_freshness_window",
        &[
            "$env:HERMES_AUTO_CONTINUE_FRESHNESS",
            ":_AUTO_CONTINUE_FRESHNESS_SECS_DEFAULT"
        ],
        |call| {
            let default: f64 = call.need(":_AUTO_CONTINUE_FRESHNESS_SECS_DEFAULT")?;
            let set: Option<String> = call
                .need("$env:HERMES_AUTO_CONTINUE_FRESHNESS")
                .unwrap_or_default();
            let set = set.filter(|set| !set.is_empty());
            let window = set.map_or(default, |set| number(&json!(set)).unwrap_or(default));
            if !window.is_finite() {
                return None;
            }
            window
        }
    ),
    flow!(
        "gateway.session_lifecycle:_is_live_turn_marker",
        |call, epoch_now: f64, max_age_seconds: f64| async {
            is_running(&Live::argument(call, "entry"), epoch_now, max_age_seconds).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._is_session_ended_in_db",
        |call, session_id: Value, session_key: Value| async {
            let this = Live::argument(call, "self");
            let wait = async {
                this.call::<bool>("_rows_pending.__contains__", [&session_id])
                    .await
            };
            if this.hold("_lock", wait).await? {
                // The chat just moved to this conversation, and its row is not in the database yet.
                return Ok(false);
            }
            let (is_known, row) = row_of(&this, (session_id, session_key)).await?;
            Ok(match row {
                _ if !is_known => false,
                None => true,
                Some(row) => row.child("end_reason").await?.is_some() || is_child(&row).await?,
            })
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._is_delegate_child_in_db",
        |call, session_id: Value, session_key: Value| async {
            let known = (session_id, session_key);
            match row_of(&Live::argument(call, "self"), known).await? {
                (true, Some(row)) => is_child(&row).await,
                _ => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._owned_row",
        |call, session_id: Value, session_key: Value| async {
            let this = Live::argument(call, "self");
            let store = if is_true(&session_key) {
                store_of(&this, session_key).await?
            } else {
                this.make("_persistence_for_session_id", [&session_id])
                    .await?
            };
            let nothing = Tuple {
                items: (false, None),
            };
            let Some(store) = store.filter(|_| is_true(&session_id)) else {
                return Ok(nothing);
            };
            match except(store.make("sessions.get", [&session_id]).await)? {
                Ok(row) => Ok(Tuple { items: (true, row) }),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!(
                        "Route row lookup failed for {}: {error}",
                        shown(&session_id)
                    );
                    Ok(nothing)
                }
            }
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._local_receipt_target",
        |call| async {
            let this = Live::argument(call, "self");
            let Some((entry, chat, store)) = bound(&this, "local").await? else {
                return Ok(None);
            };
            let work = async {
                let receipt = store.part_of("bindings.receipt", [chat]).await?;
                let (route, key) = (
                    receipt.field::<Value>("route").await?,
                    entry.field::<Value>("session_key").await?,
                );
                if route != key {
                    return Ok(None);
                }
                let id: Value = receipt.call("entry.__getitem__", ["session_id"]).await?;
                Ok(Some(shown(&id)).filter(|id| !id.is_empty()))
            };
            unless(
                work.await,
                &[
                    "AuthorityRefusal",
                    "KeyError",
                    "TypeError",
                    "AttributeError",
                ],
            )
            .map(Option::flatten)
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._api_bound",
        |call| async {
            let this = Live::argument(call, "self");
            let Some((entry, chat, store)) = bound(&this, "api_server").await? else {
                return Ok(false);
            };
            let work = async {
                let Some(binding) = store.make("bindings.api_binding", [chat]).await? else {
                    return Ok(false);
                };
                let key: Value = binding.call("entry.__getitem__", ["session_key"]).await?;
                Ok(key == entry.field::<Value>("session_key").await?)
            };
            unless(work.await, &["ValueError", "KeyError", "TypeError"])
                .map(Option::unwrap_or_default)
        }
    ),
    plain!(
        "gateway.session_lifecycle:SessionLifecycleMixin._route_reset_reason",
        &[".entry.suspended"],
        |call| is_true(&call.need::<Value>(".entry.suspended")?).then_some("suspended")
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_entry",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            update(&this, &session_key, &Change::Python(this.given("mutate"))).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_entry_metadata",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let change = Change::Python(this.given("mutate"));
            update_metadata(&this, &session_key, &change).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_all_entries_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let changed = update_all(&this, &Change::PythonIfTrue(this.given("mutate"))).await?;
            Ok(changed.len())
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.suspend_session",
        |call, session_key: String| async {
            update(&Live::argument(call, "self"), &session_key, &Change::Stop).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker",
        |call, session_key: String, token: Option<String>, expected_token: Option<String>| async {
            let this = Live::argument(call, "self");
            let started_at = this.given_or_none("started_at");
            let turn = Candidate::Turn {
                token,
                started_at,
                expected: expected_token,
            };
            candidate(&this, &session_key, &turn).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.mark_turn_active",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let token = Uuid::new_v4().simple().to_string();
            // The next start compares this time with times of the messages, and its time zone can be another one.
            let now = own(&this, "datetime.now")
                .part_of("", [own(&this, "UTC")])
                .await?;
            let known = (session_key, &token, now);
            let is_marked = this.says("_persist_turn_marker", known).await?;
            Ok(is_marked.then_some(token))
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.clear_turn_active",
        |call, session_key: String, token: Value| async {
            let known = (session_key, Value::Null, Value::Null);
            let named = json!({"expected_token": token});
            Live::argument(call, "self")
                .call_named::<bool>("_persist_turn_marker", known, named)
                .await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes",
        |call, max_age_seconds: f64| async {
            strikes(&Live::argument(call, "self"), max_age_seconds).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.suspend_sessions",
        |call| async {
            let this = Live::argument(call, "self");
            let keys: HashSet<String> = this
                .function("builtins:list", [this.given("session_keys")])
                .await?;
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let changed = update_all(&this, &Change::StopAll(keys)).await?;
            Ok(changed.into_iter().flatten().collect())
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.recover_interrupted_turns",
        |call, max_age_seconds: f64| async {
            recover(&Live::argument(call, "self"), max_age_seconds).await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.discard_active_turn_markers",
        |call| async {
            let changed = update_all(&Live::argument(call, "self"), &Change::Forget).await?;
            Ok(changed.len())
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.mark_resume_pending",
        |call, session_key: String, reason: String| async {
            update(
                &Live::argument(call, "self"),
                &session_key,
                &Change::Resume(reason),
            )
            .await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending",
        |call, session_key: String| async {
            candidate(
                &Live::argument(call, "self"),
                &session_key,
                &Candidate::Resumed,
            )
            .await
        }
    ),
    flow!(
        "gateway.session_lifecycle:SessionLifecycleMixin.prune_old_entries",
        |call, max_age_days: Option<f64>| async {
            match max_age_days.filter(|days| *days > 0.0) {
                Some(days) => forget_quiet(&Live::argument(call, "self"), days).await,
                None => Ok(0),
            }
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    super::own(any, "session_lifecycle", name)
}

/// The settings of the model in a row. It is text or already a dictionary.
fn config_of(value: Option<&Value>) -> Map<String, Value> {
    let read;
    let value = match value {
        Some(Value::String(text)) => {
            read = parse(text).unwrap_or_default();
            Some(&read)
        }
        value => value,
    };
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Whether a chat took over this conversation: after `/new`, or because the person chose it.
fn is_taken(config: &Map<String, Value>) -> bool {
    config.contains_key("_reset_from") || config.get("_chat_adopted").is_some_and(is_true)
}

/// The row of a conversation, and whether the database answered.
async fn row_of<'a>(this: &Live<'a>, known: (Value, Value)) -> Step<(bool, Option<Live<'a>>)> {
    let answer = this.part_of("_owned_row", known).await?;
    Ok((answer.value(0).await?, answer.item(1).await?))
}

/// The route, the chat and the database when the route belongs to this app. Only the queue moves such a route.
async fn bound<'a>(this: &Live<'a>, app: &str) -> Step<Option<(Live<'a>, String, Live<'a>)>> {
    let Some(entry) = this.given_or_none("entry") else {
        return Ok(None);
    };
    let known: Option<String> = entry.known_field("origin.platform.value").await?;
    if known.as_deref() != Some(app) {
        return Ok(None);
    }
    let Some(store) = store_of(this, entry.field::<Value>("session_key").await?).await? else {
        return Ok(None);
    };
    let chat: Value = entry.field("origin.chat_id").await?;
    Ok(Some((entry, shown(&chat), store)))
}

/// `None` for an error of the database or of one of these classes. Another error goes on.
fn unless<T>(result: Step<T>, classes: &[&str]) -> Step<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if is_store_failure(&error) || classes.contains(&error.class_name()) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Changes a route in memory, and writes all routes after that. The change can say that there is nothing to write.
pub(super) async fn update<'a>(this: &Live<'a>, key: &str, change: &Change<'a>) -> Step<bool> {
    this.call::<Value>("_ensure_loaded", ()).await?;
    let next = async || this.part_of("_routing_save_locked", ()).await;
    let work = async {
        let Some(entry) = entry_of(this, key).await? else {
            return Ok(None);
        };
        if change.apply(&entry).await?.is_none() {
            return Ok(None);
        }
        let waits: bool = this.field("_state.awaits_db_reconcile").await?;
        Ok(Some(if waits { None } else { Some(next().await?) }))
    };
    let Some(save) = this.hold("_lock", work).await? else {
        return Ok(false);
    };
    let save = if let Some(save) = save {
        save
    } else {
        // The database is back. Its rows come first, so that the write keeps the routes that only it has.
        this.call::<Value>("_ensure_loaded", ()).await?;
        this.hold("_lock", next()).await?
    };
    persist(this, &save).await?;
    Ok(true)
}

/// Changes a small thing in a route. After that only this route goes to the database.
pub(super) async fn update_metadata<'a>(
    this: &Live<'a>,
    key: &str,
    change: &Change<'a>,
) -> Step<bool> {
    this.call::<Value>("_ensure_loaded", ()).await?;
    let work = async {
        match entry_of(this, key).await? {
            Some(entry) => Ok(change.apply(&entry).await?.is_some()),
            None => Ok(false),
        }
    };
    let is_new = this.hold("_lock", work).await?;
    if is_new {
        this.call::<Value>("_save_entry", [key]).await?;
    }
    Ok(is_new)
}

/// Changes all routes, and writes them once. Each changed route gives its key, when the change counts it.
async fn update_all<'a>(this: &Live<'a>, change: &Change<'a>) -> Step<Vec<Option<String>>> {
    this.call::<Value>("_ensure_loaded", ()).await?;
    let work = async {
        let mut changed = Vec::new();
        for entry in this.part_of("_entries.values", ()).await?.items().await? {
            match change.apply(&entry).await? {
                Some(true) => changed.push(Some(entry.field("session_key").await?)),
                Some(false) => changed.push(None),
                None => {}
            }
        }
        // A route of an app that is not there yet changes too.
        let held: super::Rows = this.field("_unparsed_routes").await?;
        for (key, row) in held {
            if let Some((row, is_counted)) = super::load::change_held(this, row, change).await? {
                this.put("_unparsed_routes", &key, row).await?;
                changed.push(is_counted.then_some(key));
            }
        }
        let save = match changed.len() {
            0 => None,
            _ => Some(this.part_of("_routing_save_locked", ()).await?),
        };
        Ok((changed, save))
    };
    let (changed, save) = this.hold("_lock", work).await?;
    if let Some(save) = save {
        persist(this, &save).await?;
        this.call::<Value>("_ensure_loaded", ()).await?;
    }
    Ok(changed)
}

/// The turns that a restart ended, one for each chat. A counter stops a chat whose turn dies again and again.
async fn strikes(this: &Live<'_>, most_age: f64) -> Step<Map<String, Value>> {
    this.call::<Value>("_ensure_loaded", ()).await?;
    let now: f64 = own(this, "time.time").call("", ()).await?;
    let name_of = async |entry: &Live<'_>| match entry.child("created_at").await? {
        Some(at) => at.call::<Value>("isoformat", ()).await,
        None => entry.field("session_id").await,
    };
    let held_entry = async |row: &Value| own(this, "_held_row_entry").make("", [row]).await;
    let work = async {
        let held: super::Rows = this.field("_unparsed_routes").await?;
        let mut found = Map::new();
        if let Some(keys) = this.given_or_none("keys") {
            let keys: Vec<String> = this.function("builtins:list", [keys]).await?;
            for key in keys {
                let entry = match (entry_of(this, &key).await?, held.get(&key)) {
                    (Some(entry), _) => Some(entry),
                    (None, Some(row)) => held_entry(row).await?,
                    _ => None,
                };
                let Some(entry) = entry else { continue };
                let token: Value = if is_running(&entry, now, most_age).await? {
                    entry.field("active_turn_token").await?
                } else {
                    Value::Null
                };
                found.insert(
                    key,
                    json!(Tuple {
                        items: (name_of(&entry).await?, token)
                    }),
                );
            }
            return Ok(found);
        }
        let keys: Vec<String> = this
            .function("builtins:list", [this.part("_entries").await?])
            .await?;
        let mut entries = Vec::new();
        for key in keys {
            entries.push((entry_of(this, &key).await?, key));
        }
        for (key, row) in &held {
            entries.push((held_entry(row).await?, key.clone()));
        }
        for (entry, key) in entries {
            if let Some(entry) = entry
                && !found.contains_key(&key)
                && is_running(&entry, now, most_age).await?
            {
                let token: Value = entry.field("active_turn_token").await?;
                found.insert(
                    key,
                    json!(Tuple {
                        items: (name_of(&entry).await?, token)
                    }),
                );
            }
        }
        Ok(found)
    };
    this.hold("_lock", work).await
}

/// After a crash, the chats whose turn still ran go on. The answer is the number of the chats that were not marked yet.
async fn recover(this: &Live<'_>, most_age: f64) -> Step<usize> {
    let now = own(this, "_now").part_of("", ()).await?;
    let seconds: f64 = own(this, "time.time").call("", ()).await?;
    let changed = update_all(
        this,
        &Change::Recover {
            now,
            seconds,
            most_age,
        },
    )
    .await?;
    Ok(changed.iter().flatten().count())
}

/// Drops the routes of chats that were quiet for more than these days. The conversations stay.
async fn forget_quiet(this: &Live<'_>, days: f64) -> Step<usize> {
    let span = own(this, "timedelta")
        .part_of_named("", (), json!({"days": days}))
        .await?;
    let now = own(this, "_now").part_of("", ()).await?;
    let latest = this.other("operator:sub").part_of("", (now, span)).await?;
    let is_quiet = async |key: &str, entry: &Live<'_>| {
        if entry.is_on("suspended").await? {
            return Ok::<_, HermesError>(false);
        }
        let last = entry.part("updated_at").await?;
        let is_old: bool = this.function("operator:lt", (last, &latest)).await?;
        let named = json!({"context": "prune"});
        Ok(is_old
            && !this
                .call_named::<bool>("_has_active_processes_safe", [key], named)
                .await?)
    };
    this.call::<Value>("_ensure_loaded", ()).await?;
    let work = async {
        let mut gone = Vec::new();
        let keys: Vec<String> = this
            .function("builtins:list", [this.part("_entries").await?])
            .await?;
        for key in &keys {
            if let Some(entry) = entry_of(this, key).await? {
                let known: String = entry.field("session_key").await?;
                if is_quiet(&known, &entry).await? {
                    gone.push(key.clone());
                }
            }
        }
        let held: super::Rows = this.field("_unparsed_routes").await?;
        for (key, row) in held {
            if !keys.contains(&key) {
                let entry = own(this, "_held_row_entry").part_of("", [row]).await?;
                if is_quiet(&key, &entry).await? {
                    gone.push(key);
                }
            }
        }
        this.call::<Value>("_state.drop_routes_locked", [&gone])
            .await?;
        let save = match gone.len() {
            0 => None,
            _ => Some(this.part_of("_routing_save_locked", ()).await?),
        };
        Ok((gone.len(), save))
    };
    let (count, save) = this.hold("_lock", work).await?;
    if let Some(save) = save {
        persist(this, &save).await?;
        this.call::<Value>("_ensure_loaded", ()).await?;
    }
    if count > 0 {
        let days: Value = this.given("max_age_days").field("").await?;
        tracing::info!(
            "SessionStore pruned {count} entries older than {} days",
            shown(&days)
        );
    }
    Ok(count)
}
