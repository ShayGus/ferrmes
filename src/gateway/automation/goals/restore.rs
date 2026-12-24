//! Heartbeats after a restart, and the count of the heartbeats that ran.

use serde_json::{Value, json};

use super::{
    super::wakes::rows::{active, entry_of},
    KEPT,
    managers::BEAT,
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::field,
    },
    busy::made,
    delivery::objects::fields_of,
    python::{json_dumps_compact, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true, is_word, members},
    },
    turn::tools::{attributes, inside, tell},
};

const TIP: &str =
    "gateway.run_heartbeat_acceptance:resolve_heartbeat_owner.<locals>.compression_tip";
const IS_CURRENT: &str = "gateway.run_heartbeat_acceptance:heartbeat_owner_is_current";
const NO_INPUT: &str = "gateway.run_heartbeat_acceptance:_route_has_no_committed_input";
const HOMES: &str = "gateway.run_heartbeat_restore:_watched_homes";
const SCAN: &str = "gateway.run_heartbeat_restore:restore_heartbeat_watches.<locals>.scan";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_heartbeat_acceptance:resolve_heartbeat_owner",
        |call| async {
            let run = Live::argument(call, "runner");
            let event = Live::argument(call, "event");
            let entry = Live::argument(call, "entry");
            let [expected] = attributes(&event, ["_heartbeat_session_id"]).await?;
            if !is_true(&expected) {
                return Ok(json!(true));
            }
            let found: Value = entry.field("session_id").await?;
            if found != expected {
                let known = json!({"runner": run, "entry": entry, "expected": expected});
                let tip = run.callback(TIP, known, &[]).await?;
                let tip: Value = run.call("_run_in_executor_with_context", [tip]).await?;
                if tip != found {
                    return Ok(json!(false));
                }
            }
            // The entry can change before the agent starts, so the event gets the id of now.
            event.set("_heartbeat_resolved_session_id", found).await?;
            let args = (&run, &event, inside(&entry, "session_key"));
            run.function(IS_CURRENT, args).await
        }
    )
    .keeps(KEPT),
    inner!(TIP, |call, expected: Value| async {
        let run = Live::argument(call, "runner");
        let key: Value = Live::argument(call, "entry").field("session_key").await?;
        let store = run
            .make("session_store._persistence_for_key", [&key])
            .await?;
        let store = store.ok_or_else(|| no_storage(&key))?;
        store.call::<Value>("lineage.tip", [expected]).await
    })
    .keeps(KEPT),
    flow!(IS_CURRENT, |call, session_key: Value| async {
        let event = Live::argument(call, "event");
        let [expected] = attributes(&event, ["_heartbeat_resolved_session_id"]).await?;
        if !is_true(&expected) {
            return Ok(true);
        }
        let find = "session_store.lookup_by_session_key";
        let now = Live::argument(call, "runner")
            .make(find, [session_key])
            .await?;
        let Some(now) = now else {
            return Ok(false);
        };
        Ok(!now.is_on("suspended").await? && now.field::<Value>("session_id").await? == expected)
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_heartbeat_acceptance:settle_heartbeat_attempt",
        |call| async {
            let event = Live::argument(call, "event");
            if event.is_on("_heartbeat_execution_started").await? {
                return Ok(());
            }
            let beat = Live::argument(call, "manager");
            if except(beat.make("abandon_fire", ()).await)?.is_err() {
                tracing::warn!("Failed to refund unexecuted heartbeat");
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(NO_INPUT, |call, route: String| async {
        let owner = Live::argument(call, "authority");
        let source = Live::argument(call, "source");
        let app: Value = source.field("platform").await?;
        let is_old = owner.other("gateway.session_detached:detached_route_of");
        if is_word(&app, "local") || is_old.says("", [&source]).await? {
            return Ok(false);
        }
        let Some(entry) = entry_of(&owner, &route).await? else {
            return Ok(false);
        };
        let find = "gateway.session_automation:wake_route_envelope";
        let proof = owner.made_by(find, (&owner, entry)).await?;
        Ok(proof.is_none())
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_heartbeat_acceptance:admit_heartbeat",
        |call, session_id: Value, route: String| async {
            admit(&Live::argument(call, "runner"), &session_id, &route).await
        }
    )
    .keeps(KEPT),
    flow!(HOMES, |call| async {
        let run = Live::argument(call, "runner");
        let mut homes = vec![json!(Object::argument("default_home"))];
        if run.is_on("config.multiplex_profiles").await? {
            let find = "gateway.run:_multiplex_profile_homes";
            let all: Vec<Tuple<(Value, Value)>> =
                run.function(find, [inside(&run, "config")]).await?;
            homes.extend(all.into_iter().map(|row| row.items.1));
        }
        let homes = made("builtins:map", &(Object::name("pathlib:Path"), homes));
        let homes = made("builtins:dict.fromkeys", &[homes]);
        run.made_by("builtins:list", [homes]).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_heartbeat_restore:restore_heartbeat_watches",
        |call| async {
            let run = Live::argument(call, "runner");
            let store = run.part("session_store").await?;
            if except(restore(&run, &store).await)?.is_err() {
                tracing::debug!("heartbeat restore scan failed; retrying on next poll");
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    inner!(SCAN, |call| async {
        scan(
            &Live::argument(call, "runner"),
            &Live::argument(call, "store"),
        )
        .await
    })
    .keeps(KEPT),
];

fn no_storage(what: &Value) -> HermesError {
    let text = format!("no storage handle for {}", str_of(what));
    HermesError::new("persistence.core.errors:StoreUnavailable", text)
}

/// Whether a row of the queue is a heartbeat.
fn is_beat(payload: &Value) -> bool {
    let native = field(payload, "native_text_v1").and_then(|row| field(row, "automation"));
    let local = field(payload, "local_automation_v1");
    [native, local]
        .into_iter()
        .flatten()
        .any(|row| field(row, "heartbeat").is_some_and(is_true))
}

/// Puts a heartbeat that is due into the queue of its chat. It says no only when the chat has no message of a person,
/// and then the caller must start the turn.
async fn admit(run: &Live<'_>, chat: &Value, route: &str) -> Done<bool> {
    let Some(owner) = active(run).await? else {
        // The gateway does not serve this profile now.
        return Ok(true);
    };
    let find = "gateway.session_persistence:authority_persistence";
    let Some(store) = owner.made_by(find, [&owner]).await? else {
        return Err(no_storage(&owner.field("profile_id").await?));
    };
    let place: Value = owner.call("logical_owner", [chat]).await?;
    let named = json!({"session_id": place});
    let rows = store.part_of_named("admissions.list", (), named).await?;
    let payloads = made("operator:attrgetter", &["payload"]);
    let payloads = made("builtins:map", &(payloads, rows));
    let payloads: Vec<Value> = run.function("builtins:list", [payloads]).await?;
    if payloads.iter().any(is_beat) {
        return Ok(true);
    }
    let beat = run.other(BEAT).part_of("", [chat]).await?;
    match beat.child("state").await? {
        Some(state) if state.says("is_due", ()).await? => {}
        _ => return Ok(true),
    }
    let source = run.given("source");
    if run
        .other(NO_INPUT)
        .says("", (&owner, &source, route))
        .await?
    {
        return Ok(false);
    }
    let prompt: Value = beat.call("due_prompt", ()).await?;
    if prompt.is_null() {
        return Ok(true);
    }
    let state = beat.part("state").await?;
    let [time, count] = attributes(&state, ["created_at", "fire_count"]).await?;
    let identity = json_dumps_compact(&("heartbeat", chat, time, count));
    let identity =
        identity.map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let named = json!({
        "text": prompt,
        "source": source,
        "internal": true,
        "message_id": identity,
        "metadata": {"gateway_session_key": route, "gateway_session_id": chat},
    });
    let new = run.other("gateway.platforms.event:MessageEvent");
    let event = new.part_of_named("", (), named).await?;
    event.set("_heartbeat_session_id", chat).await?;
    let args = (run.given("adapter"), &event, identity);
    let taken = owner.make("admit_automation", args).await;
    if taken.is_err() {
        let [is_taken] = attributes(&event, ["_gateway_accepted"]).await?;
        if is_taken != true {
            beat.make("abandon_fire", ()).await?;
        }
    }
    taken.map(|_| true)
}

async fn restore(run: &Live<'_>, store: &Live<'_>) -> Done<()> {
    let scan = run
        .callback(SCAN, json!({"runner": run, "store": store}), &[])
        .await?;
    let found = run.part_of("_run_in_executor_with_context", [scan]).await?;
    for row in found.items().await? {
        let (key, chat): (Value, Value) = (row.value(0).await?, row.value(2).await?);
        // The chat can have a new conversation since the scan.
        if store.call::<Value>("peek_session_id", [&key]).await? == chat {
            let args = (key, row.item(1).await?, chat);
            tell(run, "_register_heartbeat_watch", args).await?;
        }
    }
    Ok(())
}

/// The chats with a heartbeat, in the settings of their own profile.
async fn scan<'a>(run: &Live<'a>, store: &Live<'a>) -> Done<Vec<Tuple<(Value, Live<'a>, Value)>>> {
    let home = match store.child("_routing_home").await? {
        Some(home) => home,
        None => {
            run.other("hermes_constants:get_hermes_home")
                .part_of("", ())
                .await?
        }
    };
    let homes = run.made_by(HOMES, (run, &home)).await?;
    let ids = Object::name("gateway.run_idle_gates:profile_active_heartbeat_ids");
    let ids = made("builtins:map", &(ids, homes));
    let ids: Vec<Value> = run.function("builtins:list", [ids]).await?;
    // Without a list, the storage could not say it, and then each chat is looked at.
    let ids: Option<Vec<Value>> = ids
        .iter()
        .map(|ids| if ids.is_null() { None } else { members(ids) })
        .collect::<Option<Vec<_>>>()
        .map(|all| all.into_iter().flatten().cloned().collect());
    if ids.as_ref().is_some_and(Vec::is_empty) {
        return Ok(Vec::new());
    }
    let scope = run.other("gateway.run:_profile_runtime_scope");
    let look = look(run, store, ids.as_deref());
    scope.within("", [home], look).await
}

/// The chats of one profile.
type Group<'a> = Vec<(Value, Value, Live<'a>)>;

async fn look<'a>(
    run: &Live<'a>,
    store: &Live<'a>,
    ids: Option<&[Value]>,
) -> Done<Vec<Tuple<(Value, Live<'a>, Value)>>> {
    let entries = store.part_of("list_sessions", ()).await?;
    let names = ["session_key", "session_id", "suspended"];
    let rows: Vec<(Value, Value, Value)> = fields_of(&entries, &names).await?;
    let mut groups: Vec<(Value, Group<'_>)> = Vec::new();
    for (place, (key, chat, suspended)) in rows.into_iter().enumerate() {
        if !is_true(&chat) || is_true(&suspended) || ids.is_some_and(|ids| !ids.contains(&chat)) {
            continue;
        }
        let find = async {
            let entry = entries.part_of("__getitem__", [place]).await?;
            if entry.child("origin").await?.is_none() {
                return Ok(None);
            }
            let source = run.part_of("_restored_source", [entry]).await?;
            let scope: Value = run.call("_profile_scope_key_for_source", [&source]).await?;
            Ok(Some((source, scope)))
        };
        match except(find.await)? {
            Ok(Some((source, scope))) => {
                let row = (key, chat, source);
                match groups.iter_mut().find(|(known, _)| *known == scope) {
                    Some((_, group)) => group.push(row),
                    None => groups.push((scope, vec![row])),
                }
            }
            Ok(None) => {}
            Err(_) => tracing::debug!("heartbeat restore for {} failed", str_of(&key)),
        }
    }
    let mut found = Vec::new();
    for (_, group) in groups {
        let Some((key, _, source)) = group.first().cloned() else {
            continue;
        };
        let check = check(run, group, &mut found);
        let done = run.within("_profile_scope_for_source", [source], check);
        if except(done.await)?.is_err() {
            tracing::debug!("heartbeat restore scope for {} failed", str_of(&key));
        }
    }
    Ok(found)
}

async fn check<'a>(
    run: &Live<'a>,
    group: Group<'a>,
    found: &mut Vec<Tuple<(Value, Live<'a>, Value)>>,
) -> Done<()> {
    for (key, chat, source) in group {
        let is_on = async {
            let beat = run.other(BEAT).part_of("", [&chat]).await?;
            beat.says("is_active", ()).await
        };
        match except(is_on.await)? {
            Ok(true) => found.push(Tuple {
                items: (key, source, chat),
            }),
            Ok(false) => {}
            Err(_) => tracing::debug!("heartbeat restore for {} failed", str_of(&key)),
        }
    }
    Ok(())
}
