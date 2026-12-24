//! The list of the chats: which conversation a chat is in, a new conversation, another one, and a deleted one.

use serde_json::{Map, Value, json};

use super::{
    Rows,
    changes::{Candidate, Change},
    entry_of,
    lifecycle::{update, update_metadata},
    persist,
    save::candidate,
    store_of,
};
use crate::gateway::{
    busy::{Step, fields, made},
    commands::step::except,
    delivery::objects::fields_of,
    python::{is_true, quoted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Set, is_word},
    },
};

const LOG: &str = "gateway.session:SessionStore.switch_session.<locals>.<lambda>";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session:_SessionFlight.__init__", |call| async {
        let this = Live::argument(call, "self");
        this.set(
            "event",
            own(&this, "threading.Event").part_of("", ()).await?,
        )
        .await?;
        this.set("result", Value::Null).await?;
        this.set("error", Value::Null).await
    }),
    flow!(
        "gateway.session:_RouteDecision.schedule_reset",
        |call, reason: String, had_activity: bool| async {
            let this = Live::argument(call, "self");
            this.set("reset_reason", reason).await?;
            this.set("reset_had_activity", had_activity).await?;
            let ended: Value = this.given("ended").field("session_id").await?;
            this.set("prev_session_id", ended).await
        }
    ),
    flow!("gateway.session:SessionStore.__init__", |call| async {
        start(&Live::argument(call, "self")).await
    }),
    flow!(
        "gateway.session:SessionStore._has_active_processes_safe",
        |call, session_key: String, context: String| async {
            let this = Live::argument(call, "self");
            let Some(has) = this.child("_has_active_processes_fn").await? else {
                return Ok(false);
            };
            match except(has.says("", [&session_key]).await)? {
                Ok(has) => Ok(has),
                Err(error) => {
                    let error = error.text();
                    tracing::warn!(
                        "has_active_processes_fn raised during {context} for {session_key}; keeping session alive: {error}"
                    );
                    Ok(true)
                }
            }
        }
    ),
    flow!(
        "gateway.session:SessionStore.has_any_sessions",
        |call| async {
            let this = Live::argument(call, "self");
            if let Some(store) = this.make("_scoped_persistence", ()).await? {
                // This conversation has a row already.
                if let Ok(has) = except(store.call::<bool>("sessions.count_at_least", [2]).await)? {
                    return Ok(has);
                }
            }
            this.call::<Value>("_ensure_loaded", ()).await?;
            let count = async { this.part("_entries").await?.length().await };
            Ok(this.hold("_lock", count).await? > 1)
        }
    ),
    flow!(
        "gateway.session:SessionStore.get_or_create_session",
        |call, force_new: bool, touch_activity: bool| async {
            get(&Live::argument(call, "self"), force_new, touch_activity).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.adopt_compression_child",
        |call, session_key: Option<String>, parent_session_id: Value, child_session_id: String| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let Some(key) = session_key.filter(|key| !key.is_empty()) else {
                    return Ok(None);
                };
                let Some(entry) = entry_of(&this, &key).await? else {
                    return Ok(None);
                };
                if entry.field::<Value>("session_id").await? != parent_session_id {
                    return Ok(None);
                }
                entry.set("session_id", child_session_id).await?;
                this.make("_routing_save_locked", [key]).await
            };
            write_if(&this, work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.update_session",
        |call,
         session_key: String,
         last_prompt_tokens: Option<i64>,
         touch_activity: bool,
         expected_session_id: Option<String>| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let Some(entry) = entry_of(&this, &session_key).await? else {
                    return Ok(None);
                };
                let names = ["session_id", "display_name", "transport_profile"];
                let (id, name, transport): (String, Value, Value) = fields(&entry, &names).await?;
                if expected_session_id.is_some_and(|expected| expected != id) {
                    return Ok(None);
                }
                if touch_activity {
                    entry
                        .set("updated_at", own(&this, "_now").part_of("", ()).await?)
                        .await?;
                }
                if let Some(count) = last_prompt_tokens {
                    entry.set("last_prompt_tokens", count).await?;
                }
                Ok(Some((id, entry.child("origin").await?, name, transport)))
            };
            let Some((id, origin, name, transport)) = this.hold("_lock", work).await? else {
                return Ok(());
            };
            this.call::<Value>("_save_entry", [&session_key]).await?;
            let named = json!({"display_name": name, "transport_profile": transport});
            let known = (id, session_key, origin);
            this.call_named::<Value>("_record_gateway_session_peer", known, named)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session:SessionStore.get_session_metadata",
        |call, session_key: String, key: String| async {
            let this = Live::argument(call, "self");
            let default = this.given_or_none("default");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                match entry_of(&this, &session_key).await? {
                    Some(entry) => entry.make("metadata.get", (key, default)).await,
                    None => Ok(default),
                }
            };
            this.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.set_session_metadata",
        |call, session_key: String, key: String| async {
            let this = Live::argument(call, "self");
            let change = Change::Metadata {
                key,
                value: this.given_or_none("value"),
            };
            update_metadata(&this, &session_key, &change).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.set_model_override",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let clean = own(&this, "sanitize_model_override");
            let model: Value = clean.call("", [this.given_or_none("override")]).await?;
            candidate(&this, &session_key, &Candidate::Model(model))
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session:SessionStore.set_session_yolo",
        |call, session_key: String, enabled: Option<bool>| async {
            update(
                &Live::argument(call, "self"),
                &session_key,
                &Change::Yolo(enabled),
            )
            .await
        }
    ),
    flow!(
        "gateway.session:SessionStore.get_model_override",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let model: Value = match entry_of(&this, &session_key).await? {
                    Some(entry) => entry.field("model_override").await?,
                    None => Value::Null,
                };
                Ok(is_true(&model).then_some(model))
            };
            this.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.reset_session",
        |call, session_key: String| async {
            reset(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.rekey_profile_routing",
        |call, old_name: Option<String>, new_name: Option<String>| async {
            let clean = |name: Option<String>| strip(&name.unwrap_or_default()).to_owned();
            rename(
                &Live::argument(call, "self"),
                &clean(old_name),
                &clean(new_name),
            )
            .await
        }
    ),
    flow!(
        "gateway.session:SessionStore.purge_profile_routing",
        |call, profile: Option<String>| async {
            let this = Live::argument(call, "self");
            let name = profile.unwrap_or_default();
            let name = strip(&name);
            if name.is_empty() {
                return Ok(0);
            }
            let start = start_of(&this, name).await?;
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let (live, held) = keys(&this).await?;
                let held = held
                    .into_iter()
                    .filter(|key| !live.contains(key))
                    .collect::<Vec<_>>();
                let gone: Vec<_> = live
                    .into_iter()
                    .chain(held)
                    .filter(|key| key.starts_with(&start))
                    .collect();
                drop_all(&this, &gone).await
            };
            drop_and_write(&this, work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.remove_by_session_id",
        |call, session_id: Option<String>| async {
            let this = Live::argument(call, "self");
            let Some(id) = session_id.filter(|id| !id.is_empty()) else {
                return Ok(0);
            };
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let ids = Set {
                    items: vec![&id],
                    is_frozen: false,
                };
                let gone: Vec<String> = this
                    .call("_state.route_keys_for_sessions_locked", [ids])
                    .await?;
                let done = drop_all(&this, &gone).await?;
                if !gone.is_empty() {
                    this.make("_state.session_owner_hints.pop", (&id, Value::Null))
                        .await?;
                }
                Ok(done)
            };
            let count = drop_and_write(&this, work).await?;
            if count > 0 {
                let end = if count == 1 { "y" } else { "ies" };
                tracing::info!(
                    "SessionStore removed {count} routing entr{end} for deleted session {id}"
                );
            }
            Ok(count)
        }
    ),
    flow!(
        "gateway.session:SessionStore.release_route",
        |call, session_key: String, session_id: String| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                if !is_in(&this, &session_key, &session_id).await? {
                    return Ok(None);
                }
                Ok(drop_all(&this, &[session_key]).await?.1)
            };
            write_if(&this, work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.restore_route",
        |call, expected_session_id: String| async {
            let this = Live::argument(call, "self");
            let entry = this.given("entry");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let (key, id): (String, String) =
                fields(&entry, &["session_key", "session_id"]).await?;
            let work = async {
                if !is_in(&this, &key, &expected_session_id).await? {
                    return Ok(None);
                }
                this.put("_entries", &key, &entry).await?;
                this.make("_routing_save_locked", [&key]).await
            };
            if !write_if(&this, work).await? {
                return Ok(false);
            }
            if store_of(&this, &key).await?.is_some() {
                this.call::<Value>("_reopen_session_row", (&key, id))
                    .await?;
            }
            this.call::<Value>("_announce_route", (key, entry)).await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.session:SessionStore.switch_session",
        |call,
         session_key: String,
         target_session_id: String,
         expected_session_id: Option<String>,
         preserve_prompt_pin: bool| async {
            let wanted = Switch {
                key: session_key,
                target: target_session_id,
                expected: expected_session_id,
                keeps_pin: preserve_prompt_pin,
            };
            wanted.run(&Live::argument(call, "self")).await
        }
    ),
    inner!(LOG, |call| async {
        let error = Live::argument(call, "error");
        let error: String = error.function("builtins:str", [&error]).await?;
        tracing::debug!("Session DB end_session failed: {error}");
        Ok(())
    }),
    flow!(
        "gateway.session:SessionStore.list_sessions",
        |call, active_minutes: Option<f64>| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_ensure_loaded", ()).await?;
            let list = async { this.part_of("_entries.values", ()).await?.items().await };
            let entries = this.hold("_lock", list).await?;
            let latest: Option<f64> = match active_minutes {
                Some(minutes) => {
                    let now = own(&this, "_now").part_of("", ()).await?;
                    Some(now.call::<f64>("timestamp", ()).await? - minutes * 60.0)
                }
                None => None,
            };
            let mut found = Vec::new();
            for entry in entries {
                // Old times have no time zone, and new ones have.
                let at: f64 = entry.call("updated_at.timestamp", ()).await?;
                if latest.is_none_or(|latest| at >= latest) {
                    found.push((at, entry));
                }
            }
            found.sort_by(|(a, _), (b, _)| b.total_cmp(a));
            Ok(found
                .into_iter()
                .map(|(_, entry)| entry)
                .collect::<Vec<_>>())
        }
    ),
    flow!(
        "gateway.session:SessionStore.lookup_by_session_id",
        |call, session_id: Option<String>| async {
            let this = Live::argument(call, "self");
            let Some(id) = session_id.filter(|id| !id.is_empty()) else {
                return Ok(None);
            };
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                let list = this.part_of("_entries.values", ()).await?;
                let list = this.other("builtins:list").part_of("", [list]).await?;
                let ids: Vec<(String, Value)> =
                    fields_of(&list, &["session_id", "session_key"]).await?;
                match ids.iter().position(|(known, _)| *known == id) {
                    Some(index) => list.item(index).await,
                    None => Ok(None),
                }
            };
            this.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.lookup_by_session_key",
        |call, session_key: Option<String>| async {
            let this = Live::argument(call, "self");
            let Some(key) = session_key.filter(|key| !key.is_empty()) else {
                return Ok(None);
            };
            this.call::<Value>("_ensure_loaded", ()).await?;
            this.hold("_lock", entry_of(&this, &key)).await
        }
    ),
    flow!(
        "gateway.session:SessionStore.peek_session_id",
        |call, session_key: Option<String>| async {
            let this = Live::argument(call, "self");
            let Some(key) = session_key.filter(|key| !key.is_empty()) else {
                return Ok(Value::Null);
            };
            this.call::<Value>("_ensure_loaded", ()).await?;
            let work = async {
                match entry_of(&this, &key).await? {
                    Some(entry) => entry.field("session_id").await,
                    None => Ok(Value::Null),
                }
            };
            this.hold("_lock", work).await
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    super::own(any, "session", name)
}

/// Changes the routes with the lock, and writes them after that. `None` means that there is nothing to write.
async fn write_if<'a>(
    this: &Live<'a>,
    work: impl Future<Output = Step<Option<Live<'a>>>>,
) -> Step<bool> {
    let Some(save) = this.hold("_lock", work).await? else {
        return Ok(false);
    };
    persist(this, &save).await?;
    Ok(true)
}

/// The number of the dropped routes, and the write that follows.
type Dropped<'a> = (usize, Option<Live<'a>>);

async fn drop_and_write<'a>(
    this: &Live<'a>,
    work: impl Future<Output = Step<Dropped<'a>>>,
) -> Step<usize> {
    let (count, save) = this.hold("_lock", work).await?;
    if let Some(save) = save {
        persist(this, &save).await?;
    }
    Ok(count)
}

/// Drops routes from the memory. The caller holds the lock.
async fn drop_all<'a>(this: &Live<'a>, keys: &[String]) -> Step<Dropped<'a>> {
    this.call::<Value>("_state.drop_routes_locked", [keys])
        .await?;
    let save = match keys.len() {
        0 => None,
        _ => Some(this.part_of("_routing_save_locked", ()).await?),
    };
    Ok((keys.len(), save))
}

/// The chats in memory, and those of apps that are not there yet.
async fn keys(this: &Live<'_>) -> Step<(Vec<String>, Vec<String>)> {
    let live = this
        .function("builtins:list", [this.part("_entries").await?])
        .await?;
    let held = this
        .function("builtins:list", [this.part("_unparsed_routes").await?])
        .await?;
    Ok((live, held))
}

/// Whether the chat is in this conversation now.
async fn is_in(this: &Live<'_>, key: &str, id: &str) -> Step<bool> {
    match entry_of(this, key).await? {
        Some(entry) => Ok(entry.field::<Value>("session_id").await? == *id),
        None => Ok(false),
    }
}

/// The first part of all keys of a profile.
async fn start_of(this: &Live<'_>, profile: &str) -> Step<String> {
    let start: String = own(this, "_session_key_namespace")
        .call("", [profile])
        .await?;
    Ok(format!("{start}:"))
}

async fn start(this: &Live<'_>) -> Step<()> {
    let new = async |name: &str| own(this, name).part_of("", ()).await;
    this.set("sessions_dir", this.given("sessions_dir")).await?;
    let config = this.given("config");
    this.set("config", &config).await?;
    this.set("_routing_state", new("RoutingIndexState").await?)
        .await?;
    for lock in [
        "_inflight_lock",
        "_legacy_slack_claim_lock",
        "_transcript_retry_lock",
        "_db_handles_lock",
    ] {
        this.set(lock, new("threading.Lock").await?).await?;
    }
    this.set("_transcript_drain_lock", new("threading.RLock").await?)
        .await?;
    this.set(
        "_claimed_legacy_slack_keys",
        this.other("builtins:set").part_of("", ()).await?,
    )
    .await?;
    for table in [
        "_inflight_sessions",
        "_transcript_reroutes",
        "_dirty_transcripts",
        "_transcript_append_failures",
        "_db_handles",
        "_profile_home_cache",
    ] {
        this.set(table, json!({})).await?;
    }
    this.set("_fts_rebuild_last_attempt_at", Value::Null)
        .await?;
    this.set(
        "_has_active_processes_fn",
        this.given_or_none("has_active_processes_fn"),
    )
    .await?;
    let writes: Option<Value> = config.known_field("write_sessions_json").await?;
    // A setting that is not there means yes.
    let writes = match writes {
        Some(writes) => is_true(&writes),
        None => {
            !this
                .function::<bool>("builtins:hasattr", (&config, "write_sessions_json"))
                .await?
        }
    };
    this.set("_write_sessions_json", writes).await?;
    this.set("_db_pinned", own(this, "_DB_UNPINNED")).await?;
    this.set("route_named", Value::Null).await?;
    let named = json!({
        "handles": this.part("_db_handles").await?, "lock": this.part("_db_handles_lock").await?,
    });
    let handles = this.other("gateway.session_db_recovery:RecoverableHandleCache");
    this.set(
        "_db_handle_cache",
        handles.part_of_named("", (), named).await?,
    )
    .await?;
    // The routes stay in one folder for the whole life of the program: the one of its start.
    let home = made("hermes_constants:get_hermes_home", &NONE);
    let home = this.function::<HermesPath>("pathlib:Path", [home]).await;
    this.set("_routing_home", except(home)?.ok()).await?;
    this.call::<Value>("_open_persistence_for_active_scope", ())
        .await
        .map(drop)
}

const NONE: [Value; 0] = [];

/// The conversation of a chat, or a new one. Messages that come at the same time share one search.
async fn get<'a>(this: &Live<'a>, is_new: bool, touches: bool) -> Step<Option<Live<'a>>> {
    let source = this.given("source");
    if own(this, "detached_route_of").says("", [&source]).await? {
        return this
            .made_by("gateway.session_detached:detached_entry", (this, &source))
            .await;
    }
    let key: String = this.call("_generate_session_key", [&source]).await?;
    let lock = own(this, "threading.Lock");
    let lock = this.part_of("_lazy", ("_inflight_lock", lock)).await?;
    this.make("_lazy", ("_inflight_sessions", this.other("builtins:dict")))
        .await?;
    let work = async {
        if let Some(known) = this.make("_inflight_sessions.get", [&key]).await? {
            return Ok((known, false));
        }
        let new = own(this, "_SessionFlight").part_of("", ()).await?;
        this.put("_inflight_sessions", &key, &new).await?;
        Ok((new, true))
    };
    let (search, is_mine) = lock.hold("", work).await?;
    if !is_mine {
        search.call::<Value>("event.wait", ()).await?;
        if let Some(error) = search.child("error").await? {
            let class = error.part("__class__").await?;
            let (module, name): (String, String) =
                fields(&class, &["__module__", "__qualname__"]).await?;
            return Err(HermesError::made(&format!("{module}:{name}"), &error));
        }
        let entry = search.part("result").await?;
        if touches {
            let key: String = entry.field("session_key").await?;
            this.call::<Value>("update_session", [key]).await?;
        }
        return Ok(Some(entry));
    }
    let named = json!({"force_new": is_new, "touch_activity": touches});
    let found = this
        .make_named("_get_or_create_session_impl", [&source], named)
        .await;
    match &found {
        Ok(entry) => search.set("result", entry).await?,
        Err(error) => search.set("error", error).await?,
    }
    search.call::<Value>("event.set", ()).await?;
    let end = async {
        this.make("_inflight_sessions.pop", (&key, Value::Null))
            .await
    };
    lock.hold("", end).await?;
    found
}

/// Starts a new conversation in a chat.
async fn reset<'a>(this: &Live<'a>, key: &str) -> Step<Option<Live<'a>>> {
    this.call::<Value>("_ensure_loaded", ()).await?;
    let given: Option<String> = match this.given_or_none("display_name") {
        Some(name) => name.field("").await?,
        None => None,
    };
    let work = async {
        let Some(old) = entry_of(this, key).await? else {
            return Ok(None);
        };
        let now = own(this, "_now").part_of("", ()).await?;
        let id: String = own(this, "_new_session_id").call("", [&now]).await?;
        let origin = old.child("origin").await?;
        let app: Value = match &origin {
            Some(origin) => origin.field("platform").await?,
            None => Value::Null,
        };
        if is_word(&app, "local") {
            return Ok(Some((old, now, id, None)));
        }
        let (name, old_id): (Option<String>, Value) =
            fields(&old, &["display_name", "session_id"]).await?;
        let app: Option<String> = old.known_field("platform.value").await?;
        let row = json!({
            "session_id": id, "session_key": key, "origin": origin,
            "source_value": app.unwrap_or_else(|| "unknown".to_owned()), "display_name": name,
            "parent_session_id": old_id,
        });
        let row: Value = this.call_named("_session_create_kwargs", (), row).await?;
        let named =
            json!({"display_name": given.as_ref().or(name.as_ref()), "is_fresh_reset": true});
        let new = this
            .part_of_named("_replace_route_locked", (key, &old, &id, &now), named)
            .await?;
        Ok(Some((old, now, id, Some((row, new)))))
    };
    let Some((old, now, id, new)) = this.hold("_lock", work).await? else {
        return Ok(None);
    };
    let Some((row, new)) = new else {
        let reset = "gateway.session_local_recovery:reset_local_session";
        return this.made_by(reset, (this, old, id, now, given)).await;
    };
    let entry = new.part_of("__getitem__", [0]).await?;
    let work = async {
        persist(this, &new.part_of("__getitem__", [1]).await?).await?;
        let named = json!({
            "end_session_id": old.field::<Value>("session_id").await?, "end_reason": "session_reset",
            "create_kwargs": row, "origin": old.child("origin").await?,
            "display_name": entry.field::<Value>("display_name").await?, "during": " during reset",
        });
        this.call_named::<Value>("_finish_route_transition", [key], named)
            .await
    };
    let done = work.await;
    this.call::<Value>("_row_settled", [&id]).await?;
    done?;
    this.call::<Value>("_announce_route", (key, &entry)).await?;
    Ok(Some(entry))
}

/// Gives all chats of a profile the new name of the profile.
async fn rename(this: &Live<'_>, old: &str, new: &str) -> Step<usize> {
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(0);
    }
    let (from, to) = (start_of(this, old).await?, start_of(this, new).await?);
    let target = |key: &str| format!("{to}{}", key.strip_prefix(&from).unwrap_or(key));
    this.call::<Value>("_ensure_loaded", ()).await?;
    let work = async {
        let (live, held) = keys(this).await?;
        let moves = |keys: &[String]| {
            keys.iter()
                .filter(|key| key.starts_with(&from))
                .cloned()
                .collect::<Vec<_>>()
        };
        let (moving, waiting) = (moves(&live), moves(&held));
        for key in moving.iter().chain(&waiting).map(|key| target(key)) {
            if live.contains(&key) || held.contains(&key) {
                let (old, new, key) = (quoted(old), quoted(new), quoted(&key));
                let text = format!(
                    "profile routing collision while renaming {old} to {new}: {key} already exists"
                );
                return Err(HermesError::new("builtins:ValueError", text));
            }
        }
        let replace = this.other("dataclasses:replace");
        for key in &moving {
            let entry = this.part_of("_entries.pop", [key]).await?;
            let mut origin = entry.child("origin").await?;
            if let Some(known) = &origin
                && known.known_field::<Value>("profile").await? == Some(json!(old))
            {
                origin = Some(
                    replace
                        .part_of_named("", [known], json!({"profile": new}))
                        .await?,
                );
            }
            let key = target(key);
            let named = json!({"session_key": key, "origin": origin});
            let entry = replace.part_of_named("", [entry], named).await?;
            this.put("_entries", key, entry).await?;
        }
        for key in &waiting {
            let mut row: Rows = this.call("_unparsed_routes.pop", [key]).await?;
            let key = target(key);
            row.insert("session_key".to_owned(), json!(key));
            if let Some(origin) = row.get_mut("origin")
                && origin["profile"] == old
            {
                origin["profile"] = json!(new);
            }
            this.put("_unparsed_routes", key, row).await?;
        }
        let gone: Vec<_> = moving.iter().chain(&waiting).collect();
        this.call::<Value>("_state.drop_routes_locked", [&gone])
            .await?;
        let save = if gone.is_empty() {
            None
        } else {
            let keys: Vec<_> = moving.iter().map(|key| target(key)).collect();
            Some(this.part_of("_routing_save_locked", keys).await?)
        };
        Ok((gone.len(), save))
    };
    drop_and_write(this, work).await
}

/// A chat goes to another conversation, for example with `/resume`.
struct Switch {
    key: String,
    target: String,
    /// The chat moves only when it is still in this conversation.
    expected: Option<String>,
    /// The first words of the conversation stay the same, because it is the same conversation in a shorter form.
    keeps_pin: bool,
}

impl Switch {
    /// The route, when it did not move since the caller looked. The caller holds the lock.
    async fn entry<'a>(&self, this: &Live<'a>) -> Step<Option<Live<'a>>> {
        let Some(entry) = entry_of(this, &self.key).await? else {
            return Ok(None);
        };
        let id: String = entry.field("session_id").await?;
        if let Some(expected) = &self.expected
            && *expected != id
        {
            let key = &self.key;
            tracing::info!(
                "Session switch for {key} refused: route moved from {expected} to {id} after the caller's snapshot"
            );
            return Ok(None);
        }
        Ok(Some(entry))
    }

    /// What the new route takes over from the old one.
    async fn fields(&self, old: &Live<'_>) -> Step<Value> {
        let names = [
            "display_name",
            "model_override",
            "yolo",
            "prompt_pin",
            "metadata",
        ];
        let (name, model, yolo, pin, metadata): (Value, Value, Value, Value, Map<String, Value>) =
            fields(old, &names).await?;
        let folder = metadata.get("terminal_cwd").filter(|_| self.keeps_pin);
        let metadata = folder.map_or_else(|| json!({}), |folder| json!({"terminal_cwd": folder}));
        let pin = if self.keeps_pin { pin } else { Value::Null };
        Ok(json!({
            "display_name": name, "model_override": model, "yolo": yolo, "prompt_pin": pin, "metadata": metadata,
        }))
    }

    async fn run<'a>(&self, this: &Live<'a>) -> Step<Option<Live<'a>>> {
        let (key, target) = (&self.key, &self.target);
        let store = store_of(this, key).await?;
        this.call::<Value>("_ensure_loaded", ()).await?;
        if this.hold("_lock", self.entry(this)).await?.is_none() {
            return Ok(None);
        }
        if store.is_some() {
            // The conversation of a helper agent belongs to the chat from now on.
            this.call::<Value>("_adopt_delegate_row", (key, target))
                .await?;
        }
        let work = async {
            let Some(old) = self.entry(this).await? else {
                return Ok(None);
            };
            if old.field::<Value>("session_id").await? == *target.as_str() {
                return Ok(Some((old, None)));
            }
            let now = own(this, "_now").part_of("", ()).await?;
            let named = self.fields(&old).await?;
            let new = this
                .part_of_named("_replace_route_locked", (key, &old, target, now), named)
                .await?;
            Ok(Some((old, Some(new))))
        };
        let (old, new) = match this.hold("_lock", work).await? {
            Some((old, Some(new))) => (old, new),
            Some((old, None)) => return Ok(Some(old)),
            None => return Ok(None),
        };
        let entry = new.part_of("__getitem__", [0]).await?;
        let work = async {
            persist(this, &new.part_of("__getitem__", [1]).await?).await?;
            if store.is_some() {
                self.follow(this, &old, &entry).await?;
            }
            Ok::<_, HermesError>(())
        };
        let done = work.await;
        this.call::<Value>("_row_settled", [target]).await?;
        done?;
        this.call::<Value>("_announce_route", (key, &entry)).await?;
        Ok(Some(entry))
    }

    /// The rows of the database follow the chat.
    async fn follow(&self, this: &Live<'_>, old: &Live<'_>, new: &Live<'_>) -> Step<()> {
        let (key, target) = (&self.key, &self.target);
        let id: Value = old.field("session_id").await?;
        if is_true(&id) {
            let log = this.callback(LOG, json!({}), &["error"]).await?;
            let known = (key, id, "session_switch");
            this.call_named::<Value>("_promote_session_reset", known, json!({"log": log}))
                .await?;
        }
        let named = json!({"log_prefix": "Session DB reopen_session failed"});
        this.call_named::<Value>("_reopen_session_row", (key, target), named)
            .await?;
        let (name, transport): (Value, Value) =
            fields(new, &["display_name", "transport_profile"]).await?;
        let named = json!({
            "display_name": name, "include_compression_ancestors": true, "transport_profile": transport,
        });
        let known = (target, key, new.child("origin").await?);
        this.call_named::<Value>("_record_gateway_session_peer", known, named)
            .await
            .map(drop)
    }
}
