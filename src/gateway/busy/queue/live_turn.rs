//! A message from Hermes Cloud that answers the running turn of its chat. It does not wait in the queue behind this
//! turn. After a new connection, the queue of each profile starts again.

use serde_json::{Value, json};

use crate::gateway::{
    busy::{Step, storage},
    commands::step::is_a,
    delivery::{caught, objects::shown},
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];
const TAKEN: &str = "gateway.session_ingress_live_turn:_consumed";
const RESTORE: &str = "gateway.session_native_recovery_routes:restore_native_source";
const NEWEST: &str = "gateway.session_native_recovery_routes:_latest_native";
const TRY: &str = "gateway.session_native_recovery_routes:_try_recover";
const PROFILES: &str = "gateway.session_authorities:serving_authorities";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_live_turn:may_answer_live_turn",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let source = Live::argument(call, "event").part("source").await?;
            let key: Value = gateway.call("_session_key_for_source", [source]).await?;
            let key = [key];
            if gateway.says("_is_session_running", &key).await?
                || gateway
                    .other("approval.clarify_gateway:has_pending")
                    .says("", &key)
                    .await?
                || gateway
                    .other("approval.slash_confirm:get_pending")
                    .says("", &key)
                    .await?
            {
                return Ok(true);
            }
            match gateway.make("_peek_session_state", &key).await? {
                Some(state) => state.is_on("persistent.update_prompt_pending").await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.session_ingress_live_turn:answers_live_turn",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let event = Live::argument(call, "event");
            if event.says("get_command", ()).await?
                || event.is_on("internal").await?
                || event.is_on("source.is_bot").await?
            {
                return Ok(false);
            }
            let id = id_of(&event).await?;
            let route = "gateway.session_ingress_live_turn:_route";
            let is_taken: Value = gateway.function(route, (&gateway, &event)).await?;
            if is_true(&is_taken)
                && let Some(id) = id
            {
                let items = id;
                remember(&gateway, json!(Tuple { items })).await?;
            }
            Ok(is_true(&is_taken))
        }
    ),
    flow!(
        "gateway.session_ingress_live_turn:_remember",
        |call, replay: Value| async { remember(&Live::name(call, TAKEN), replay).await }
    ),
    flow!(
        "gateway.session_ingress_live_turn:_stopped_key",
        |call| async {
            let id = Live::argument(call, "replay")
                .part_of("__iter__", ())
                .await?;
            let id: Vec<Value> = id.function("builtins:list", [&id]).await?;
            let items = stopped_id(&Live::argument(call, "event"), id).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_ingress_live_turn:remember_stopped",
        |call| async {
            let event = Live::argument(call, "event");
            if let Some(id) = id_of(&event).await? {
                let items = stopped_id(&event, id).await?;
                remember(&event, json!(Tuple { items })).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress_live_turn:_replay_key",
        |call| async {
            let id = id_of(&Live::argument(call, "event")).await?;
            Ok(id.map(|items| Tuple { items }))
        }
    ),
    flow!(
        "gateway.session_ingress_live_turn:was_consumed",
        |call| async {
            let event = Live::argument(call, "event");
            let Some(id) = id_of(&event).await? else {
                return Ok(false);
            };
            let taken = event.other(TAKEN);
            let items = id.clone();
            if taken.call("__contains__", [Tuple { items }]).await? {
                return Ok(true);
            }
            let items = stopped_id(&event, id).await?;
            taken.call("__contains__", [Tuple { items }]).await
        }
    ),
    flow!("gateway.session_ingress_live_turn:_route", |call| async {
        route(call).await
    }),
    flow!(
        "gateway.session_native_recovery_routes:_latest_native",
        |call, owner: Value| async {
            let store = storage(&Live::argument(call, "authority")).await?;
            let named = json!({"session_id": owner, "payload_marker": "native_text_v1"});
            let row = store
                .make_named("admissions.latest_admission", (), named)
                .await?;
            match row {
                Some(row) => row.child("payload").await,
                None => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.session_native_recovery_routes:recovered_native_source",
        |call, owner: Value| async {
            let gateway = Live::argument(call, "runner");
            let known = (Live::argument(call, "authority"), owner);
            if let Some(newest) = gateway.made_by(NEWEST, known).await? {
                match gateway.made_by(RESTORE, (newest, &gateway)).await {
                    // The queue of the profile gives the exact reason, and keeps its messages.
                    Err(error) if is_a(&gateway, &error, REFUSED).await? => {}
                    source => return source,
                }
            }
            gateway
                .make("_restored_source", [Live::argument(call, "entry")])
                .await
        }
    ),
    flow!(
        "gateway.session_native_recovery_routes:verified_restored_relay_source",
        |call| async { relay_source(call).await }
    ),
    flow!(
        "gateway.session_native_recovery_routes:recover_after_late_connection",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let owners = gateway.other(PROFILES).part_of("", [&gateway]).await?;
            for owner in owners.items().await? {
                let known = (&gateway, &owner);
                if !gateway.function::<bool>(TRY, &known).await? {
                    let again = "gateway.session_native_recovery_routes:_retry_recovery";
                    let again = gateway.other(again).later("", &known).await?;
                    let task = gateway
                        .other("asyncio:create_task")
                        .later("", [again])
                        .await?;
                    gateway
                        .call::<Value>("_retain_background_task", [task])
                        .await?;
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_native_recovery_routes:_try_recover",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let owner = Live::argument(call, "authority");
            let recover = "gateway.run_runtime:recover_profile_native_sessions";
            let done = gateway.function::<Value>(recover, (&gateway, &owner)).await;
            if caught(done)?.is_err() {
                let profile = profile_of(&owner).await?;
                tracing::warn!("Native recovery after a late Relay connection failed ({profile})");
                return Ok(false);
            }
            Ok(true)
        }
    ),
    flow!(
        "gateway.session_native_recovery_routes:_retry_recovery",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let owner = Live::argument(call, "authority");
            let waits = "gateway.session_native_recovery_routes:_RECOVERY_RETRY_DELAYS";
            let waits: Vec<Value> = gateway
                .function("builtins:list", [gateway.other(waits)])
                .await?;
            for wait in waits {
                let sleep = "gateway.session_native_recovery_routes:asyncio.sleep";
                gateway.function::<Value>(sleep, [wait]).await?;
                let runs: Option<Value> = gateway.known_field("_running").await?;
                if !runs.is_none_or(|runs| is_true(&runs))
                    || gateway.function(TRY, (&gateway, &owner)).await?
                {
                    return Ok(());
                }
            }
            let profile = profile_of(&owner).await?;
            tracing::error!(
                "Native recovery for {profile} gave up; queued input runs at the next restart or reconnect"
            );
            Ok(())
        }
    ),
];

async fn profile_of(owner: &Live<'_>) -> Step<String> {
    let profile: Option<Value> = owner.known_field("profile_id").await?;
    Ok(profile.map_or_else(|| "?".to_owned(), |profile| shown(&profile)))
}

/// What a message has when Hermes Cloud sends it again.
async fn id_of(event: &Live<'_>) -> Step<Option<Vec<Value>>> {
    let id: Value = event.field("message_id").await?;
    if !is_true(&id) {
        return Ok(None);
    }
    let source = event.part("source").await?;
    let profile: Option<Value> = source.known_field("profile").await?;
    let (app, chat): (Value, Value) =
        crate::gateway::busy::fields(&source, &["platform.value", "chat_id"]).await?;
    Ok(Some(vec![profile.unwrap_or_default(), app, chat, id]))
}

/// The same for a message that the person stopped. A later change of the message is another one.
async fn stopped_id(event: &Live<'_>, mut id: Vec<Value>) -> Step<Vec<Value>> {
    let more = ["source.thread_id", "source.user_id", "edit_revision"];
    let more: Vec<Value> = crate::gateway::busy::fields(event, &more).await?;
    id.extend(more);
    Ok(id)
}

/// Keeps the ids of the last messages that a running turn took. They are not in the queue, so the queue does not know
/// them.
async fn remember(any: &Live<'_>, id: Value) -> Step<()> {
    let taken = any.other(TAKEN);
    taken.put("", id, Value::Null).await?;
    let most = any.other("gateway.session_ingress_live_turn:_CONSUMED_MAX");
    let most: usize = most.call("__int__", ()).await?;
    while taken.length().await? > most {
        let named = json!({"last": false});
        taken.call_named::<Value>("popitem", (), named).await?;
    }
    Ok(())
}

/// Gives the message to the question that waits, or to the running turn. `true`: it is used.
async fn route(call: &Call) -> Step<bool> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let source = event.part("source").await?;
    let key: Value = gateway.call("_session_key_for_source", [&source]).await?;
    let known = (&event, &source, &key);
    let answer: Value = gateway.call("_hm_pending_reply_intercepts", known).await?;
    if !answer.is_null() {
        let answer = Some(answer).filter(is_true);
        event.set("_consumer_reply", answer).await?;
        return Ok(true);
    }
    let runs = gateway.says("_is_session_running", [&key]).await?;
    let approve = "_route_plaintext_approval_while_busy";
    if runs && gateway.says(approve, (&event, &key)).await? {
        return Ok(true);
    }
    // A chat with `/mute` still gives answers to questions.
    if gateway.says("_mute_drops", [&event]).await? {
        return Ok(true);
    }
    Ok(runs && gateway.says("_hm_busy_preempt", known).await?)
}

/// The place of a chat that came through Hermes Cloud. It counts only when the present connection proves it.
async fn relay_source(call: &Call) -> Step<Option<Live<'_>>> {
    let gateway = Live::argument(call, "runner");
    let entry = Live::argument(call, "entry");
    let (session, key): (Value, Value) =
        crate::gateway::busy::fields(&entry, &["session_id", "session_key"]).await?;
    let owners = gateway.other(PROFILES).part_of("", [&gateway]).await?;
    for owner in owners.items().await? {
        let chat: Value = owner.call("logical_owner", [&session]).await?;
        let Some(newest) = gateway.made_by(NEWEST, (&owner, chat)).await? else {
            continue;
        };
        let envelope: Value = newest.call("__getitem__", ["native_text_v1"]).await?;
        let proof = envelope
            .get("provenance")
            .and_then(|proof| proof.get("relay"));
        if envelope.get("route") != Some(&key) || proof.is_none() {
            continue;
        }
        match gateway.made_by(RESTORE, (newest, &gateway)).await {
            Err(error) if is_a(&gateway, &error, REFUSED).await? => {}
            source => return source,
        }
    }
    Ok(None)
}
