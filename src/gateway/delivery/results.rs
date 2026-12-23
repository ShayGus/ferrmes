//! Gives each result of a program or of a helper agent in the background to its chat, one time. It is the fourth
//! part of `gateway/run_notifications.py` of Hermes.
//!
//! More than one watcher can offer the same result, and results that come together go out as one message. An answer
//! `true` means that the chat took the message, `false` means "try again later", and `None` means that nothing is left
//! to do.

use serde_json::{Value, json};

use super::{
    Result, caught,
    notices::{API, api_session, app_of, count_of, takes_messages},
    objects::{method_in_thread, put, quoted, said, shown},
    owner::ENDED_BY_PERSON,
    python_text::{len, strip},
    values::is_true,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Dict, Object, Set, Tuple},
};

const REFUSED: &str = "gateway.wake:WakeNotAccepted";
const LEDGER: &str = "gateway.run_notifications:_ledger";
const ASYNCIO: &str = "gateway.run_notifications:asyncio";
const RENDERING: &str = "agent.completion_notices.rendering";
const ENTER: &str = "gateway.run_notifications:completion_event_scope_or_refuse";
const PROCESSES: &str = "terminal_backends.process_registry:process_registry";
const WRITE: &str = "gateway.run:_format_gateway_process_notification";
const REDACT: &str = "gateway.run:_redact_gateway_user_facing_secrets";

const CLAIM: &str = "gateway.run_notifications:GatewayNotificationsMixin._preflight_completion_delivery.<locals>.<lambda>";
const RESTORE: &str = "gateway.run_notifications:GatewayNotificationsMixin._restore_secondary_completion_ledgers.<locals>.<lambda>";
const SWEEP: &str = "gateway.run_notifications:GatewayNotificationsMixin._sweep_orphaned_completion_ledgers.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._completion_delivery_identity",
        &[],
        |call, evt: Dict| async { identity_of(&Live::argument(call, "evt"), &evt.0).await }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._mark_completions_delivered_locked",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            for identity in Live::argument(call, "identities").items().await? {
                this.call::<Value>("_completion_deliveries_inflight.discard", [&identity])
                    .await?;
                let done = this.part("_completion_deliveries_delivered").await?;
                done.call::<Value>("__setitem__", (identity, Value::Null))
                    .await?;
            }
            let done = this.part("_completion_deliveries_delivered").await?;
            let most: usize = this.field("_completion_delivery_retention").await?;
            while done.length().await? > most {
                done.make_named("popitem", (), json!({"last": false}))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._completion_identity_seen",
        &[],
        |call, claim: Value| async {
            let this = Live::argument(call, "self");
            let identity = Live::argument(call, "identity");
            let look = async {
                let now = "_completion_deliveries_inflight";
                let is_known = this
                    .says(&format!("{now}.__contains__"), [&identity])
                    .await?
                    || this
                        .says("_completion_deliveries_delivered.__contains__", [&identity])
                        .await?;
                if is_true(&claim) && !is_known {
                    this.call::<Value>(&format!("{now}.add"), [&identity])
                        .await?;
                }
                Ok(is_known)
            };
            this.hold("_completion_delivery_lock", look).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._classify_completion_target",
        &[],
        |call, parent_session_id: Value, session_key: Value| async {
            let this = Live::argument(call, "self");
            let owner = (parent_session_id, session_key);
            let owner = this.part_of("_classify_completion_owner", owner).await?;
            owner.value::<Value>(0).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._classify_completion_owner",
        &[],
        |call, parent_session_id: Value, session_key: Value| async {
            let this = Live::argument(call, "self");
            let (verdict, owner, target) =
                Box::pin(owner_of(&this, parent_session_id, &session_key)).await?;
            Ok(Tuple {
                items: (verdict, owner, target),
            })
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._settle_durable_claim",
        &[],
        |call, kind: String| async {
            let (name, failure) = match kind.as_str() {
                "drop" => ("drop", "Could not drop durable completion claim"),
                "release" => ("release", "Could not release durable completion claim"),
                "defer" => ("defer", "Could not defer unadmitted completion claim"),
                "complete" => ("complete", "Could not acknowledge durable completion claim"),
                _ => return Err(HermesError::new("builtins:KeyError", kind)),
            };
            let settle = format!("agent.subagents.background:{name}_completion_delivery");
            let claim = [
                Object::argument("delegation_id"),
                Object::argument("claim_id"),
            ];
            if caught(Live::name(call, &settle).call::<Value>("", claim).await)?.is_err() {
                if name == "complete" {
                    tracing::warn!("{failure}");
                } else {
                    tracing::debug!("{failure}");
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._completion_delivery_ready",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            Box::pin(is_ready(&this, &Live::argument(call, "evt"))).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._preflight_completion_delivery",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let claim = match Live::optional(call, "claim") {
                Some(claim) => claim,
                None => this.part_of("_CompletionClaim", ()).await?,
            };
            Box::pin(prepare(&this, &Live::argument(call, "evt"), &claim)).await?;
            Ok(claim)
        }
    ),
    inner!(CLAIM, &[], |call, delegation: Value, claim: String| async {
        let take = Live::name(call, "agent.subagents.background:claim_completion_delivery");
        let is_ours = take.says("", (delegation, &claim)).await?;
        Ok(is_ours.then_some(claim))
    }),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._completion_event_scope",
        &[],
        |call| async {
            scope_for(&Live::argument(call, "self"), &Live::argument(call, "evt")).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_completion_notification",
        &[],
        |call, synth_text: Value| async {
            let this = Live::argument(call, "self");
            let event = Live::argument(call, "evt");
            let enter = this.other(ENTER);
            let Some(scope) = enter
                .make("", (&this, &event, "completion notification"))
                .await?
            else {
                return Ok(Value::Null);
            };
            let siblings = json!({"sibling_claims": Live::argument(call, "sibling_claims")});
            let deliver = "_deliver_completion_notification_scoped";
            let work = this.call_named(deliver, (synth_text, event), siblings);
            scope.hold("", work).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_completion_notification_scoped",
        &[],
        |call, synth_text: Value| async {
            let this = Live::argument(call, "self");
            let event = Live::argument(call, "evt");
            let siblings = Live::argument(call, "sibling_claims");
            Box::pin(deliver(&this, &synth_text, event, &siblings)).await
        }
    ),
    plain!(
        "gateway.run_notifications:GatewayNotificationsMixin._event_route_key",
        &[],
        |_call, evt: Dict, fields: Tuple<Vec<String>>| {
            let items = fields.items.iter().map(|name| said(&evt.0, name));
            Tuple {
                items: items.collect::<Vec<_>>(),
            }
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._format_coalesced_process_completions",
        &[],
        |call| async {
            let entries = Live::argument(call, "entries").items().await?;
            let mut events = Vec::new();
            for entry in entries {
                events.extend(entry.item(1).await?);
            }
            one_text(&events, &Live::name(call, REDACT)).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._record_coalesced_completion_siblings",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut identities = Vec::new();
            for event in Live::argument(call, "events").items().await? {
                identities.extend(this.make("_completion_delivery_identity", [event]).await?);
            }
            let note = this.call::<Value>("_mark_completions_delivered_locked", [identities]);
            this.hold("_completion_delivery_lock", note).await.map(drop)
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._flush_process_completion_batch",
        &[],
        |call| async {
            let batch = Batch {
                this: Live::argument(call, "self"),
                key: Live::argument(call, "key"),
                task: Live::name(call, ASYNCIO).later("current_task", ()).await?,
            };
            Box::pin(batch.send()).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._settle_batch_waiters",
        &[],
        |call| async {
            for entry in Live::argument(call, "entries").items().await? {
                if let Some(waiter) = entry.item(2).await?
                    && !waiter.says("done", ()).await?
                {
                    waiter
                        .call::<Value>("set_result", [Object::argument("result")])
                        .await?;
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._cancel_process_completion_batch_tasks",
        &[],
        |call| async { stop_batches(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._enqueue_process_completion_notification",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let text = Live::argument(call, "synth_text");
            Box::pin(add_to_batch(&this, text, Live::argument(call, "evt"))).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._enrich_async_delegation_routing",
        &[],
        |call, evt: Dict| async {
            if evt.0.get("platform").is_some_and(is_true) {
                return Ok(());
            }
            let event = Live::argument(call, "evt");
            let parse = "gateway.session:parse_session_key";
            let parsed: Option<Dict> = event.function(parse, [said(&evt.0, "session_key")]).await?;
            let parsed = parsed.unwrap_or_default().0;
            if parsed.is_empty() {
                return Ok(());
            }
            for name in ["platform", "chat_type", "chat_id"] {
                let value = parsed.get(name).cloned().unwrap_or_else(|| "".into());
                put(&event, name, value).await?;
            }
            for name in ["scope_id", "thread_id"] {
                if let Some(value) = parsed.get(name).filter(|value| is_true(value)) {
                    put(&event, name, value).await?;
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_async_delegation_group",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let group = Live::argument(call, "group");
            // All results of the group belong to the same chat.
            let first = group.item(0).await?;
            let enter = this.other(ENTER);
            let what = "async delegation completions";
            let Some(scope) = enter.make("", (&this, first, what)).await? else {
                return Ok(Value::Null);
            };
            let work = this.call("_deliver_async_delegation_group_scoped", [group]);
            scope.hold("", work).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_async_delegation_group_scoped",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let group = Live::argument(call, "group").items().await?;
            Box::pin(deliver_group(&this, group)).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._restore_secondary_completion_ledgers",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let queue = this.other(PROCESSES).child("completion_queue").await?;
            let work = this.callback(RESTORE, json!({"queue": queue}), &[]).await?;
            let homes = Live::argument(call, "profile_homes");
            let all = "_each_secondary_ledger";
            this.call::<Value>(all, (homes, work, "Restored"))
                .await
                .map(drop)
        }
    ),
    inner!(RESTORE, &[], |call| async {
        let restore = "agent.subagents.background:restore_undelivered_completions";
        let restore = Live::name(call, restore);
        restore
            .call::<Value>("", [Live::argument(call, "queue")])
            .await
    }),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._sweep_orphaned_completion_ledgers",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let queue = this.other(PROCESSES).child("completion_queue").await?;
            let sweep = "agent.subagents.background:sweep_orphaned_completions";
            match caught(this.function::<i64>(sweep, [&queue]).await)? {
                Ok(0) => {}
                Ok(count) => tracing::info!("Re-offered {count} orphaned async completion(s)"),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Orphaned async completion sweep failed: {error}");
                }
            }
            let work = this.callback(SWEEP, json!({"queue": queue}), &[]).await?;
            let homes = match this.child("_served_profile_homes").await? {
                Some(homes) => json!(homes.part_of("items", ()).await?),
                None => json!([]),
            };
            let all = "_each_secondary_ledger";
            let work = (homes, work, "Re-offered orphaned");
            this.call::<Value>(all, work).await.map(drop)
        }
    ),
    inner!(SWEEP, &[], |call| async {
        let sweep = Live::name(
            call,
            "agent.subagents.background:sweep_orphaned_completions",
        );
        sweep
            .call::<Value>("", [Live::argument(call, "queue")])
            .await
    }),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._each_secondary_ledger",
        &[],
        |call, verb: String| async {
            let this = Live::argument(call, "self");
            let work = Live::argument(call, "fn");
            let main: Value = this
                .known_field("_primary_profile_name")
                .await?
                .unwrap_or_default();
            for home in Live::argument(call, "profile_homes").items().await? {
                let name: Value = home.value(0).await?;
                if name == main {
                    continue;
                }
                let count = async {
                    let path = this.made_by("pathlib:Path", [home.item(1).await?]).await?;
                    let enter = this.other("gateway.run:_profile_runtime_scope");
                    enter.within("", [path], work.call::<i64>("", ())).await
                };
                let count = caught(count.await)?;
                let name = quoted(&this, &name).await?;
                match count {
                    Ok(0) => {}
                    Ok(count) => tracing::info!(
                        "{verb} {count} undelivered async completion(s) for profile {name}"
                    ),
                    Err(_) => {
                        tracing::warn!("Could not replay async completions for profile {name}");
                    }
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._async_delegation_watcher",
        &[],
        |call, interval: Value| async {
            Box::pin(watch(&Live::argument(call, "self"), interval)).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._delegation_ledger_ops_live",
        &[],
        |call, budget: f64| async {
            Live::name(call, LEDGER)
                .call::<Value>("quiesce", [budget.min(1.0)])
                .await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._back_off_refused_completions",
        &[],
        |call| async {
            for event in Live::argument(call, "group").items().await? {
                let about: Dict = event.field("").await?;
                let step = count_of(&about.0, "_watch_retry_step") + 1;
                put(&event, "_watch_retry_step", step).await?;
                let next = event.other("gateway.run_notifications:_refusal_retry_at");
                let next: Value = next.call("", [step]).await?;
                put(&event, "_watch_next_retry_at", next).await?;
            }
            Ok(())
        }
    ),
];

/// The name of one result. It stays the same when more than one watcher offers the result. `None` is a result without
/// a name, which can go out twice.
async fn identity_of<'a>(
    event: &Live<'a>,
    about: &serde_json::Map<String, Value>,
) -> Result<Option<Live<'a>>> {
    let kind = said(about, "type");
    let tuple = async |items: [&str; 3]| event.made_by("builtins:tuple", [items]).await;
    if kind == "async_delegation" {
        let id = said(about, "delegation_id");
        if id.is_empty() {
            return Ok(None);
        }
        if !about.get("task_failure_notice").is_some_and(is_true) {
            return tuple([&kind, &id, ""]).await;
        }
        // A note about one failed task is not the result of the whole work.
        let task = about.get("results").and_then(Value::as_array);
        let task = task.and_then(|tasks| tasks.first()?.get("task_index"));
        let task = task.map_or_default(shown);
        return tuple([&kind, &id, &format!("task_failure:{task}")]).await;
    }
    let mut is_notice = matches!(
        kind.as_str(),
        "watch_match" | "watch_disabled" | "heartbeat"
    );
    if !is_notice {
        let kinds = event.other("gateway.run_notifications:WAKE_NOTICE_KINDS");
        is_notice = kinds.says("__contains__", [&kind]).await?;
    }
    if is_notice && about.get("event_id").is_some_and(is_true) {
        let Some(process) = about.get("session_id") else {
            return Err(HermesError::new("builtins:KeyError", "session_id"));
        };
        return tuple([&kind, &shown(process), &shown(&about["event_id"])]).await;
    }
    if kind != "completion" {
        return Ok(None);
    }
    // The time of the start is a part of it, because an old number can come again.
    let start = event.make("get", ["started_at"]).await?;
    let name = "gateway.run_notifications:process_completion_identity";
    event
        .made_by(name, (said(about, "session_id"), start))
        .await
}

/// Whether a chat can take the result now: `deliver`, `retry` or `terminal`, then the session that started the work,
/// and the one that gets the result.
async fn owner_of(this: &Live<'_>, parent: Value, key: &Value) -> Result<(Value, Value, Value)> {
    let none = |verdict: Value| Ok((verdict, "".into(), "".into()));
    let Some(store) = this.child("persistence").await? else {
        return none("retry".into());
    };
    let mut entry = None;
    if is_true(key) {
        let find = async {
            let chats = this.part("session_store").await?;
            method_in_thread(&chats, "_ensure_loaded", json!([])).await?;
            chats.make("_entries.get", [key]).await
        };
        let Ok(found) = caught(find.await)? else {
            tracing::debug!("Completion route lookup failed for {}", shown(key));
            return none("retry".into());
        };
        entry = found;
    }
    let now: Value = match &entry {
        Some(entry) => entry.field("session_id").await?,
        None => "".into(),
    };
    let found = this
        .part_of("_lookup_completion_owner", (parent, now, key))
        .await?;
    let mut verdict: Value = found.value(0).await?;
    let owner: Value = found.value(1).await?;
    let row = found.item(2).await?;
    let mut target = owner.clone();
    let rows = store.part("aio").await?;
    let closed = (&rows, &entry, &owner, &row);
    let closed: Value = this.call("_closed_local_target", closed).await?;
    if is_true(&closed) {
        (verdict, target) = ("deliver".into(), closed);
    } else if verdict == "deliver"
        && let Some(row) = &row
        && row.is_on("ended_at").await?
    {
        let reason: Value = row.field("end_reason").await?;
        if reason == "compression" {
            let find = "_resolve_compression_lineage_target";
            let found = this.part_of(find, (&rows, &entry, &owner)).await?;
            (verdict, target) = (found.value(0).await?, found.value(1).await?);
        } else if ENDED_BY_PERSON.iter().any(|known| reason == *known) {
            // The person closed this session. A session that ended alone still gets its results.
            verdict = "terminal".into();
        }
    }
    if verdict != "deliver" {
        return none(verdict);
    }
    let target = if is_true(&target) {
        target
    } else {
        owner.clone()
    };
    Ok((verdict, owner, target))
}

/// Whether the owner and the way to it are there. A try without them would only count as a failed one.
async fn is_ready(this: &Live<'_>, event: &Live<'_>) -> Result<bool> {
    let about: Dict = event.field("").await?;
    let about = about.0;
    let parent = said(&about, "parent_session_id");
    let parent = strip(&parent);
    if !parent.is_empty() {
        let owner = (parent, said(&about, "session_key"));
        let verdict: Value = this.call("_classify_completion_target", owner).await?;
        if verdict != "deliver" {
            // The delivery itself ends a result for a closed session.
            return Ok(verdict == "terminal");
        }
    }
    let source = method_in_thread(this, "_build_process_event_source", json!([event])).await?;
    let (adapter, key) = match &source {
        Some(source) => {
            let app = app_of(source).await?;
            let adapter = this
                .make("_resolve_injection_adapter", (&app, source))
                .await?;
            let profile: Value = source.known_field("profile").await?.unwrap_or_default();
            (adapter, Some((profile, app)))
        }
        None if api_session(&about).is_empty() => (None, None),
        None => {
            let adapter = this.make("adapters.get", [Object::name(API)]).await?;
            if let Some(adapter) = &adapter
                && takes_messages(adapter).await?
            {
                return Ok(false);
            }
            (adapter, None)
        }
    };
    let told = Set::<Value> {
        items: Vec::new(),
        is_frozen: false,
    };
    let told = ("_completion_no_transport_warned", told);
    let told = this.part_of("__dict__.setdefault", told).await?;
    let place = key.clone().map(|items| Tuple { items });
    let Some(adapter) = adapter else {
        // A stop of the gateway does not wait for such a result.
        put(event, "_no_transport", true).await?;
        if let (Some(source), Some((_, app))) = (&source, &key)
            && !told.says("__contains__", [&place]).await?
        {
            told.call::<Value>("add", [&place]).await?;
            let has_profiles = this.is_on("config.multiplex_profiles").await?;
            let why = this.other("gateway.run_notifications:_held_reason");
            let why: String = why.call("", (source, app, has_profiles)).await?;
            tracing::warn!("Async completion held: {why}");
        }
        return Ok(false);
    };
    told.call::<Value>("discard", [&place]).await?;
    event
        .call::<Value>("pop", ("_no_transport", Value::Null))
        .await?;
    if takes_messages(&adapter).await? {
        return Ok(true);
    }
    // Such a program gets the result through the database.
    let Some(open) = adapter.method("_ensure_store").await? else {
        return Ok(false);
    };
    let store = method_in_thread(&open, "", json!([])).await;
    Ok(caught(store)?.map_or_else(
        |_| {
            tracing::debug!("Async-completion delivery DB unavailable");
            false
        },
        |store| store.is_some(),
    ))
}

/// Claims the result in the database and finds its chat, before the chat gets it. An adapter that takes a message is
/// no proof that the chat has it. The claim fills step by step, so that a stop in the middle can still give it back.
async fn prepare(this: &Live<'_>, event: &Live<'_>, claim: &Live<'_>) -> Result<()> {
    let about: Dict = event.field("").await?;
    let about = about.0;
    let kind = said(&about, "type");
    let is_helper = kind == "async_delegation";
    let refuse = async || {
        claim.set("proceed", false).await?;
        claim.set("early_result", false).await
    };
    if is_helper && !this.says("_completion_delivery_ready", [event]).await? {
        return refuse().await;
    }
    let is_part = event.other("agent.subagents.background:is_interim_delegation_event");
    // A note about one task has the name of the whole work, but it is not its result.
    if is_helper && !is_part.says("", [event]).await? {
        let id = said(&about, "delegation_id");
        if !id.is_empty() {
            match caught(take(this, &id).await)? {
                Ok(Some(name)) => {
                    claim.set("delegation_id", &id).await?;
                    claim.set("claim_id", name).await?;
                }
                Ok(None) => return claim.set("proceed", false).await,
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("Could not claim durable async completion {id}: {error}");
                    return refuse().await;
                }
            }
        }
    } else if kind != "completion" {
        return Ok(());
    }
    let parent = said(&about, "parent_session_id");
    let parent = strip(&parent);
    if parent.is_empty() {
        return Ok(());
    }
    // After a `/new`, the result of the old session must not go to the new one.
    let owner = (parent, said(&about, "session_key"));
    let owner = this.part_of("_classify_completion_owner", owner).await?;
    claim
        .set("owner_session_id", owner.value::<Value>(1).await?)
        .await?;
    claim
        .set("proven_session_id", owner.value::<Value>(2).await?)
        .await?;
    let verdict: Value = owner.value(0).await?;
    if verdict == "retry" {
        refuse().await?;
        return claim.set("defer", true).await;
    }
    if verdict != "terminal" {
        return Ok(());
    }
    if is_helper {
        let id: Value = claim.field("delegation_id").await?;
        let name: Value = claim.field("claim_id").await?;
        let shown = if is_true(&id) {
            shown(&id)
        } else {
            "<legacy>".to_owned()
        };
        tracing::warn!(
            "Async delegation {shown} targets permanently-gone session {parent}; terminally dropping delivery (result \
             remains in the delegation records)."
        );
        settle(this, vec![("drop", id, name)]).await?;
    } else {
        let process = said(&about, "session_id");
        let process = if process.is_empty() {
            "<unknown>"
        } else {
            &process
        };
        tracing::warn!(
            "Background process {process} completion targets permanently-gone session {parent} (user boundary such as \
             /new); dropping notification (output remains available via process(action='log'))."
        );
    }
    claim.set("proceed", false).await
}

/// Claims a result in the database. `None` means that somebody else has it.
async fn take(this: &Live<'_>, id: &str) -> Result<Option<String>> {
    let number: Value = this.function("builtins:id", [this]).await?;
    let unique = this.other("uuid:uuid4").part_of("", ()).await?;
    let unique: String = unique.field("hex").await?;
    let claim = format!("gateway:{}:{unique}", shown(&number));
    let work = json!({"delegation": id, "claim": claim});
    let work = this.callback(CLAIM, work, &[]).await?;
    let settle = this.child("_settle_durable_claim").await?;
    let taken: Value = this.other(LEDGER).call("claim", (settle, work, id)).await?;
    Ok(is_true(&taken).then_some(claim))
}

/// Ends claims in the database.
async fn settle(this: &Live<'_>, ops: Vec<(&str, Value, Value)>) -> Result<()> {
    let ops: Vec<_> = ops.into_iter().map(|items| Tuple { items }).collect();
    let settle = this.child("_settle_durable_claim").await?;
    let ledger = this.other(LEDGER);
    let all = ledger.call::<Value>("settle_claims", (settle, ops));
    all.await.map(drop)
}

/// The scope of the profile that an event belongs to. A watcher starts without one, and then the chat of another
/// profile looks as if it were gone.
async fn scope_for<'a>(this: &Live<'a>, event: &Live<'a>) -> Result<Option<Live<'a>>> {
    let about: Dict = event.field("").await?;
    let about = about.0;
    let mut source = this.make("_build_process_event_source", [event]).await?;
    let mut has_profile = match &source {
        Some(source) => source.is_on("profile").await?,
        None => false,
    };
    let key = said(&about, "session_key");
    let key = strip(&key);
    if !has_profile {
        // The key of an older conversation names its profile.
        let session = this.other("gateway.run_notifications:detached_session_id");
        let session: Value = session.call("", [key]).await?;
        if is_true(&session) {
            let find = "session_store._named_profile_for_key";
            let profile: Value = this.call(find, [key]).await?;
            if is_true(&profile) {
                let local = Object::name("gateway.run_notifications:Platform.LOCAL");
                let named = json!({"platform": local, "chat_id": session, "profile": profile});
                let class = this.other("gateway.run_notifications:SessionSource");
                source = class.make_named("", (), named).await?;
                has_profile = true;
            }
        }
    }
    let Some(source) = source.filter(|_| has_profile) else {
        let session = api_session(&about);
        if !session.is_empty() && this.is_on("config.multiplex_profiles").await? {
            return this
                .make("_served_api_server_event_scope", (event, session))
                .await;
        }
        let main = "tui_gateway.launch_profile_policy:async_launch_profile_scope_if_multiplexed";
        return this.made_by(main, ()).await;
    };
    let home = this
        .part_of("_resolve_profile_home_for_source", [source])
        .await?;
    let now: Value = this
        .function("hermes_constants:get_hermes_home_override", ())
        .await?;
    if now == this.function::<Value>("builtins:str", [&home]).await? {
        return this.made_by("contextlib:nullcontext", ()).await;
    }
    this.made_by("gateway.run:_async_profile_runtime_scope", [home])
        .await
}

/// How far one delivery came.
#[derive(Default)]
struct Delivery {
    is_accepted: bool,
    /// No other watcher may send this result now.
    has_identity: bool,
    is_refused: bool,
}

async fn deliver(
    this: &Live<'_>,
    text: &Value,
    event: Live<'_>,
    siblings: &Live<'_>,
) -> Result<Value> {
    let is_shown = this.other(&format!("{RENDERING}:should_surface_notification"));
    if !is_shown.says("", [&event]).await? {
        return Ok(Value::Null);
    }
    let key: Value = event.call("get", ["session_key"]).await?;
    let key = if is_true(&key) {
        shown(&key)
    } else {
        String::new()
    };
    let restore = this.other("gateway.run_notifications:restore_completion_route");
    restore.call::<Value>("", (this, key)).await?;
    let follow = this.other("gateway.run_notifications:follow_detached_pin");
    let event = follow.part_of("", (this, event)).await?;
    let identity = this.make("_completion_delivery_identity", [&event]).await?;
    let siblings: Vec<_> = {
        let mut all = Vec::new();
        for sibling in siblings.items().await? {
            all.extend(sibling.item(0).await?.map(|event| (event, sibling)));
        }
        all
    };
    let mut claim = this.part_of("_CompletionClaim", ()).await?;
    let mut state = Delivery::default();
    let work = async {
        claim = this
            .part_of("_preflight_completion_delivery", (&event, &claim))
            .await?;
        if !claim.is_on("proceed").await? {
            return claim.field("early_result").await;
        }
        send(
            this,
            text,
            &event,
            identity.as_ref(),
            &claim,
            &siblings,
            &mut state,
        )
        .await
    };
    let result = match work.await {
        // A final refusal counts as a try, so that the result goes away after some of them. The others do not count.
        Err(error) if error.is(REFUSED) => {
            state.is_refused = !is_true(error.field("permanent"));
            Ok(false.into())
        }
        result => result,
    };
    if state.has_identity && !state.is_accepted {
        let forget = "_completion_deliveries_inflight.discard";
        let forget = this.call::<Value>(forget, [&identity]);
        this.hold("_completion_delivery_lock", forget).await?;
    }
    let end = if state.is_accepted {
        "complete"
    } else if state.is_refused || claim.is_on("defer").await? {
        "defer"
    } else {
        "release"
    };
    let mut ops = vec![(
        end,
        claim.field("delegation_id").await?,
        claim.field("claim_id").await?,
    )];
    for (event, sibling) in &siblings {
        let id: Value = event.call("get", ["delegation_id"]).await?;
        let id = if is_true(&id) {
            shown(&id)
        } else {
            String::new()
        };
        ops.push((end, id.into(), sibling.value(1).await?));
    }
    settle(this, ops).await?;
    if state.is_accepted && !siblings.is_empty() {
        let events: Vec<_> = siblings.iter().map(|(event, _)| event).collect();
        this.call::<Value>("_record_coalesced_completion_siblings", [events])
            .await?;
    }
    result
}

async fn send(
    this: &Live<'_>,
    text: &Value,
    event: &Live<'_>,
    identity: Option<&Live<'_>>,
    claim: &Live<'_>,
    siblings: &[(Live<'_>, Live<'_>)],
    state: &mut Delivery,
) -> Result<Value> {
    if this.child("session_authority").await?.is_some() {
        let admission = this.other("gateway.session_automation:completion_admission");
        if admission.make("", (this, event)).await?.is_some() {
            // The chat has it already, only the note about it is lost.
            state.is_accepted = true;
            return Ok(true.into());
        }
    }
    if let Some(identity) = identity {
        let named = json!({"claim": true});
        let is_known = this.call_named("_completion_identity_seen", [identity], named);
        if is_true(&is_known.await?) {
            return Ok(Value::Null);
        }
        state.has_identity = true;
    }
    let mut more = json!({});
    let owner: Value = claim.field("owner_session_id").await?;
    if is_true(&owner) {
        more["parent_session_id"] = owner;
        more["proven_session_id"] = claim.field("proven_session_id").await?;
    }
    // A turn that does not find its chat offers these again.
    let mut ids: Vec<Value> = Vec::new();
    if claim.is_on("claim_id").await? {
        ids.push(claim.field("delegation_id").await?);
    }
    for (event, sibling) in siblings {
        if is_true(&sibling.value(1).await?) {
            ids.push(event.call("__getitem__", ["delegation_id"]).await?);
        }
    }
    more["completion_ids"] = ids.into();
    let event = this
        .other("builtins:dict")
        .part_of_named("", [event], more)
        .await?;
    let named = json!({"raise_not_accepted": true});
    let sent: Value = this
        .call_named("_inject_watch_notification", (text, event), named)
        .await?;
    if sent != true {
        return Ok(sent);
    }
    state.is_accepted = true;
    if let Some(identity) = identity {
        let identities = [Tuple { items: [identity] }];
        let note = this.call::<Value>("_mark_completions_delivered_locked", identities);
        this.hold("_completion_delivery_lock", note).await?;
    }
    Ok(sent)
}

/// One message for some programs that ended together.
async fn one_text(events: &[Live<'_>], redact: &Live<'_>) -> Result<String> {
    const MOST_PROGRAMS: usize = 10;
    const MOST_LETTERS: usize = 800;
    let mut lines = vec![
        format!(
            "[IMPORTANT: {} background processes completed for this session.",
            events.len()
        ),
        "Treat these results as one completion batch and send at most one consolidated user-facing response."
            .to_owned(),
    ];
    for event in events.iter().take(MOST_PROGRAMS) {
        let about: Dict = event.field("").await?;
        let known = |name: &str, other: &str| {
            let value = said(&about.0, name);
            if value.is_empty() {
                other.to_owned()
            } else {
                value
            }
        };
        // The secrets go before the cut, because half of a secret does not look like one.
        let output: String = redact.call("", [known("output", "")]).await?;
        let output = strip(&output);
        let count = len(output);
        let end = output
            .char_indices()
            .nth(count.saturating_sub(MOST_LETTERS));
        let code = about
            .0
            .get("exit_code")
            .map_or_else(|| "None".to_owned(), shown);
        lines.push(format!(
            "\n- {}: exit_code={code}, reason={}",
            known("session_id", "unknown"),
            known("completion_reason", "exited"),
        ));
        if count > MOST_LETTERS {
            let end = end.map_or("", |(start, _)| &output[start..]);
            lines.push(format!("[… truncated …]\n{end}"));
        } else if !output.is_empty() {
            lines.push(output.to_owned());
        }
    }
    let more = events.len().saturating_sub(MOST_PROGRAMS);
    if more > 0 {
        lines.push(format!(
            "\n- … and {more} more completion(s); inspect them with the process tool if they affect the conclusion."
        ));
    }
    lines.push(
        "If a result does not change the current conclusion, absorb it silently.]".to_owned(),
    );
    Ok(lines.join("\n"))
}

const BATCHES: &str = "_completion_notification_batches";
const BATCH_TASKS: &str = "_completion_notification_batch_tasks";
const FLUSHES: &str = "_completion_notification_batch_flush_tasks";
const WINDOW: &str = "_completion_notification_batch_window";
const STOPPING: &str = "_completion_notification_batches_stopping";

/// Programs that end within a short time, with the same chat.
struct Batch<'a> {
    this: Live<'a>,
    key: Live<'a>,
    /// The task that sends the batch.
    task: Option<Live<'a>>,
}

impl<'a> Batch<'a> {
    async fn send(&self) -> Result<()> {
        let mut entries = None;
        let sent = self.collect_and_send(&mut entries).await;
        let (delivered, result) = match sent {
            Ok(delivered) => (delivered, Ok(())),
            Err(error) if error.is_cancel() => {
                if entries.is_none() {
                    entries = Some(self.take().await?);
                }
                (false.into(), Err(error))
            }
            Err(_) => {
                tracing::error!("Coalesced process completion delivery failed");
                (false.into(), Ok(()))
            }
        };
        // Each watcher must get an answer: `false` is "try again", and `None` is the end.
        let entries = entries.map_or_else(|| json!([]), |entries| json!(entries));
        self.this
            .call::<Value>("_settle_batch_waiters", (entries, delivered))
            .await?;
        self.leave().await?;
        result
    }

    async fn take(&self) -> Result<Live<'a>> {
        let take = format!("{BATCHES}.pop");
        self.this.part_of(&take, (&self.key, json!([]))).await
    }

    /// The next program of this chat starts a new batch. Another task can have the place already.
    async fn leave(&self) -> Result<()> {
        let tasks = self.this.part(BATCH_TASKS).await?;
        if let (Some(now), Some(task)) = (tasks.later("get", [&self.key]).await?, &self.task)
            && now.same(task).await?
        {
            tasks.later("pop", (&self.key, Value::Null)).await?;
        }
        Ok(())
    }

    async fn collect_and_send(&self, taken: &mut Option<Live<'a>>) -> Result<Value> {
        let this = &self.this;
        let window: Value = this.field(WINDOW).await?;
        this.other(ASYNCIO).call::<Value>("sleep", [window]).await?;
        let batch = self.take().await?;
        let entries = batch.items().await?;
        if !entries.is_empty() {
            *taken = Some(batch);
        }
        self.leave().await?;
        let mut left = Vec::new();
        for entry in &entries {
            left.extend(entry.item(1).await?.map(|event| (entry, event)));
        }
        let Some((_, first)) = left.first() else {
            return Ok(false.into());
        };
        let has_authority = this.child("session_authority").await?.is_some();
        if has_authority {
            // The chat can have some of them already, from before a restart.
            let enter = this.other(ENTER);
            let what = "process completion batch";
            let Some(scope) = enter.make("", (this, first, what)).await? else {
                return Ok(Value::Null);
            };
            let count = left.len();
            let first = first.clone();
            let all = left;
            let look = async {
                let route = this.other("gateway.run_notifications:batch_admission_route");
                let route: Value = route.call("", (this, first, count)).await?;
                let admission = this.other("gateway.session_automation:completion_admission");
                let mut left = Vec::new();
                for (entry, event) in all {
                    let named = json!({"route": route});
                    if admission
                        .make_named("", (this, &event), named)
                        .await?
                        .is_none()
                    {
                        left.push((entry, event));
                    }
                }
                Ok(left)
            };
            left = scope.hold("", look).await?;
            if left.is_empty() {
                return Ok(true.into());
            }
        }
        let text: Value = if let [(entry, _)] = left.as_slice() {
            entry.value(0).await?
        } else {
            let entries: Vec<_> = left.iter().map(|(entry, _)| entry).collect();
            this.call("_format_coalesced_process_completions", [entries])
                .await?
        };
        let events: Vec<_> = left.iter().map(|(_, event)| event).collect();
        let shown = this.other(&format!("{RENDERING}:process_completion_display_text"));
        let shown: Value = shown.call("", [&events]).await?;
        let mut delivered = Value::Null;
        // When the chat has the first one already, the next one carries the text.
        for event in &events {
            let mut more = json!({"_display_text": shown});
            if has_authority {
                more["_automation_identities"] = identities(this, &events).await?;
            }
            let event = this
                .other("builtins:dict")
                .part_of_named("", [event], more)
                .await?;
            let deliver = "_deliver_completion_notification";
            delivered = this.call(deliver, (&text, event)).await?;
            if !delivered.is_null() {
                break;
            }
        }
        if delivered == true && entries.len() > 1 {
            let mut events = Vec::new();
            for entry in &entries {
                events.extend(entry.item(1).await?);
            }
            this.call::<Value>("_record_coalesced_completion_siblings", [events])
                .await?;
        }
        Ok(delivered)
    }
}

/// The names of the results for the new session code of Hermes.
async fn identities(this: &Live<'_>, events: &[&Live<'_>]) -> Result<Value> {
    let name = this.other("gateway.session_automation:producer_identity");
    let mut names = Vec::new();
    for event in events {
        names.push(json!(name.make("", (this, event)).await?));
    }
    Ok(names.into())
}

/// Ends all batches before the connections to the chat apps close.
async fn stop_batches(this: &Live<'_>) -> Result<()> {
    this.set(STOPPING, true).await?;
    let mut tasks = Vec::new();
    if let Some(all) = this.child(FLUSHES).await? {
        for task in all.items().await? {
            if !task.says("done", ()).await? {
                tasks.push(task);
            }
        }
    }
    for task in &tasks {
        task.call::<Value>("cancel", ()).await?;
    }
    if !tasks.is_empty() {
        let named = json!({"return_exceptions": true});
        this.other(ASYNCIO)
            .make_named("gather", tasks, named)
            .await?;
    }
    if let Some(batches) = this.child(BATCHES).await? {
        for entries in batches.part_of("values", ()).await?.items().await? {
            this.call::<Value>("_settle_batch_waiters", (entries, false))
                .await?;
        }
    }
    for name in [BATCHES, BATCH_TASKS, FLUSHES] {
        if let Some(all) = this.child(name).await? {
            all.call::<Value>("clear", ()).await?;
        }
    }
    Ok(())
}

/// Adds the end of a program to the batch of its chat, and waits for the delivery.
async fn add_to_batch(this: &Live<'_>, text: Live<'_>, event: Live<'_>) -> Result<Value> {
    // A program that nobody wants to see must not stop the others.
    let enter = this.other(ENTER);
    let Some(scope) = enter.make("", (this, &event, "process completion")).await? else {
        return Ok(Value::Null);
    };
    let is_shown = this.other(&format!("{RENDERING}:should_surface_notification"));
    if !scope.hold("", is_shown.says("", [&event])).await? {
        return Ok(Value::Null);
    }
    // Some tests make a gateway without these fields.
    for (name, first) in [
        (BATCHES, json!({})),
        (BATCH_TASKS, json!({})),
        (
            FLUSHES,
            json!(Set::<Value> {
                items: Vec::new(),
                is_frozen: false
            }),
        ),
        (WINDOW, json!(0.1)),
        (STOPPING, json!(false)),
        (
            "_background_tasks",
            json!(Set::<Value> {
                items: Vec::new(),
                is_frozen: false
            }),
        ),
    ] {
        if this.child(name).await?.is_none() {
            this.set(name, first).await?;
        }
    }
    if this.is_on(STOPPING).await? {
        return Ok(false.into());
    }
    // After a `/new`, the results of the old and of the new session are not one batch.
    let fields: Tuple<Vec<String>> = this.field("_COMPLETION_BATCH_KEY_FIELDS").await?;
    let mut fields = fields.items;
    fields.extend([
        "parent_session_id".to_owned(),
        "origin_session_id".to_owned(),
    ]);
    let key: Value = this
        .call("_event_route_key", (&event, Tuple { items: fields }))
        .await?;
    let asyncio = this.other(ASYNCIO);
    let waiter = asyncio.part_of("get_running_loop", ()).await?;
    let waiter = waiter.later("create_future", ()).await?;
    let batch = format!("{BATCHES}.setdefault");
    let batch = this.part_of(&batch, (&key, json!([]))).await?;
    let entry = Tuple {
        items: (text, event, &waiter),
    };
    batch.call::<Value>("append", [entry]).await?;
    let tasks = this.part(BATCH_TASKS).await?;
    if !tasks.says("__contains__", [&key]).await? {
        let work = this
            .later("_flush_process_completion_batch", [&key])
            .await?;
        let task = asyncio.later("create_task", [work]).await?;
        tasks.call::<Value>("__setitem__", (&key, &task)).await?;
        this.later("_retain_background_task", [&task]).await?;
        let flushes = this.child(FLUSHES).await?;
        this.later("_track_task_in", (flushes, task)).await?;
    }
    asyncio.call("ensure_future", [waiter]).await
}

const DELIVER: &str = "_deliver_completion_notification";

/// Sends the results of some helper agents of the same chat as one turn.
async fn deliver_group(this: &Live<'_>, group: Vec<Live<'_>>) -> Result<Value> {
    let write = this.other(WRITE);
    let route = this.other("gateway.run_notifications:batch_admission_route");
    let route: Value = route.call("", (this, group.first(), group.len())).await?;
    let get = async |event: &Live<'_>, name: &str| {
        let value: Value = event.call("get", [name]).await?;
        Result::<String>::Ok(if is_true(&value) {
            shown(&value)
        } else {
            String::new()
        })
    };
    if let Some(first) = group.first()
        && !get(first, "origin_session_id").await?.is_empty()
    {
        // The HTTP interface starts no turn for a result, so each one goes out alone.
        let mut is_refused = false;
        for event in &group {
            let text: Value = write.call("", [event]).await?;
            if is_true(&text) {
                is_refused |= this.call::<Value>(DELIVER, (text, event)).await? == false;
            }
        }
        return Ok((!is_refused).into());
    }
    let has_authority = this.child("session_authority").await?.is_some();
    let mut left: Vec<(Live<'_>, Value)> = Vec::new();
    let mut is_done = false;
    for event in group {
        let text: Value = write.call("", [&event]).await?;
        if !is_true(&text) {
            continue;
        }
        if has_authority {
            let admission = this.other("gateway.session_automation:completion_admission");
            let named = json!({"route": route});
            if admission
                .make_named("", (this, &event), named)
                .await?
                .is_some()
            {
                is_done |= this.call::<Value>(DELIVER, (text, event)).await? == true;
                continue;
            }
        }
        let parent = get(&event, "parent_session_id").await?;
        if !parent.is_empty() {
            let owner = (parent, get(&event, "session_key").await?);
            let verdict: Value = this.call("_classify_completion_target", owner).await?;
            if verdict == "terminal" {
                this.call::<Value>(DELIVER, (text, event)).await?;
                continue;
            }
        }
        if let Some(identity) = this.make("_completion_delivery_identity", [&event]).await?
            && this.says("_completion_identity_seen", [identity]).await?
        {
            continue;
        }
        left.push((event, text));
    }
    if left.is_empty() {
        return Ok(if is_done { true.into() } else { Value::Null });
    }
    Box::pin(deliver_together(this, &left)).await
}

/// Sends these results as one turn. Each one has its event and its text.
async fn deliver_together(this: &Live<'_>, left: &[(Live<'_>, Value)]) -> Result<Value> {
    let Some((first, first_text)) = left.first() else {
        return Ok(Value::Null);
    };
    if left.len() == 1 {
        return this.call(DELIVER, (first_text, first)).await;
    }
    // One result that cannot go out holds the group, before any of them counts a try.
    for (event, _) in left {
        if !this.says("_completion_delivery_ready", [event]).await? {
            return Ok(false.into());
        }
    }
    let others: Vec<_> = left[1..].iter().map(|items| Tuple { items }).collect();
    let claim = this.other(LEDGER);
    let claim = claim
        .make("claim_async_delegation_siblings", (this, others))
        .await?;
    let Some(claimed) = claim else {
        return Ok(false.into());
    };
    let mut siblings = Vec::new();
    let mut texts = vec![shown(first_text)];
    for sibling in claimed.items().await? {
        texts.push(sibling.value(1).await?);
        let claim: Value = sibling.value(2).await?;
        siblings.extend(sibling.item(0).await?.map(|event| (event, claim)));
    }
    if siblings.is_empty() {
        return this.call(DELIVER, (first_text, first)).await;
    }
    let text = format!(
        "[IMPORTANT: {} background subagent delegations completed for this session. Treat these results as one \
         completion batch and send at most one consolidated user-facing response. If a result does not change the \
         current conclusion, absorb it silently.]\n\n{}",
        texts.len(),
        texts.join("\n\n"),
    );
    let mut first = first.clone();
    if this.child("session_authority").await?.is_some() {
        let mut all = vec![&first];
        all.extend(siblings.iter().map(|(event, _)| event));
        let mut more = json!({"_automation_identities": identities(this, &all).await?});
        // One failed helper wakes the parent, and so does one that the parent goes on from.
        for (name, check) in [
            ("_sibling_failed", "delegation_wakes_parent"),
            ("_sibling_resumes", "completion_resumes_parent"),
        ] {
            let check = this.other(&format!("{RENDERING}:{check}"));
            for (event, _) in &siblings {
                if check.says("", [event]).await? {
                    more[name] = true.into();
                    break;
                }
            }
        }
        first = this
            .other("builtins:dict")
            .part_of_named("", [&first], more)
            .await?;
    }
    let claims: Vec<_> = siblings.iter().map(|items| Tuple { items }).collect();
    let named = json!({"sibling_claims": claims});
    let delivered: Value = this.call_named(DELIVER, (text, first), named).await?;
    if delivered.is_null() {
        // The first one went out some other way, so the others get a new try.
        for (event, _) in &siblings {
            this.other(PROCESSES)
                .call::<Value>("completion_queue.put", [event])
                .await?;
        }
    }
    Ok(delivered)
}

const SWEEPER: &str = "_orphan_sweep_task";
const SWEPT_AT: &str = "_orphan_sweep_finished_at";
const DELIVERY: &str = "_async_delivery_task";

/// Sends the results of helper agents and the notes about programs, also when nobody writes in a chat.
async fn watch(this: &Live<'_>, interval: Value) -> Result<()> {
    let asyncio = this.other(ASYNCIO);
    // The chat apps connect in this time.
    asyncio.call::<Value>("sleep", [3]).await?;
    while this.is_on("_running").await? {
        clean_up(this).await?;
        if let Err(error) = caught(Box::pin(send_queue(this)).await)? {
            let error = error.text();
            tracing::debug!("Async delegation watcher error: {error}");
        }
        asyncio.call::<Value>("sleep", [&interval]).await?;
    }
    if let Some(delivery) = running(this, DELIVERY).await? {
        wait_for(this, &delivery, json!(5.0)).await?;
    }
    Ok(())
}

/// The task in this field, when it is not done.
async fn running<'a>(this: &Live<'a>, name: &str) -> Result<Option<Live<'a>>> {
    let Some(task) = this.child(name).await? else {
        return Ok(None);
    };
    Ok(if task.says("done", ()).await? {
        None
    } else {
        Some(task)
    })
}

/// Waits for a task, but not longer than this. Says whether the task is done.
async fn wait_for(this: &Live<'_>, task: &Live<'_>, time: Value) -> Result<bool> {
    let named = json!({"timeout": time});
    let done = this
        .other(ASYNCIO)
        .part_of_named("wait", [[task]], named)
        .await?;
    Ok(is_true(&done.value(0).await?))
}

async fn a_moment(this: &Live<'_>) -> Result<Value> {
    this.other(LEDGER).field("WATCHER_WAIT_S").await
}

/// Offers the results of programs of Hermes that ended before they could send them. It looks for them now and then.
async fn clean_up(this: &Live<'_>) -> Result<()> {
    if running(this, SWEEPER).await?.is_some() {
        return Ok(());
    }
    let clock = this.other("gateway.run_notifications:time.monotonic");
    let now: f64 = clock.call("", ()).await?;
    if let Some(last) = this.known_field::<f64>(SWEPT_AT).await? {
        let pause = this.other("agent.subagents.background:ORPHAN_SWEEP_INTERVAL_S");
        if now - last < pause.field("").await? {
            return Ok(());
        }
    }
    let work = this
        .other(LEDGER)
        .later("run_orphan_sweep", (this, clock))
        .await?;
    let task = this.other(ASYNCIO).later("create_task", [work]).await?;
    let Some(task) = task else {
        return Ok(());
    };
    task.set("_hermes_supervised_watcher", true).await?;
    let kept = this.later("_retain_background_task", [&task]).await?;
    this.set(SWEEPER, kept).await?;
    if !wait_for(this, &task, a_moment(this).await?).await? {
        tracing::debug!("Orphaned async completion sweep still running; continuing queue drain");
    }
    Ok(())
}

async fn send_queue(this: &Live<'_>) -> Result<()> {
    let processes = this.other(PROCESSES);
    let queue = processes.part("completion_queue").await?;
    this.call::<Value>("_drain_watch_notifications", [&queue])
        .await?;
    let ready = this.other("gateway.run_notifications:take_ready");
    let ready = ready.part_of("", (&queue, 0)).await?;
    let (mut results, mut others) = (Vec::new(), Vec::new());
    for event in ready.items().await? {
        if event.call::<Value>("get", ["type"]).await? == "async_delegation" {
            results.push(event);
        } else {
            others.push(event);
        }
    }
    let put_back = async |events: &[Live<'_>]| {
        for event in events {
            queue.call::<Value>("put", [event]).await?;
        }
        let release = this.other("gateway.run_notifications:release");
        release.call::<Value>("", [events]).await.map(drop)
    };
    // Each program has a watcher of its own for its end.
    put_back(&others).await?;
    // One batch goes out at a time. A slow database holds only this one, and the notes above still go out.
    if let Some(delivery) = running(this, DELIVERY).await? {
        put_back(&results).await?;
        wait_for(this, &delivery, a_moment(this).await?).await?;
    } else if !results.is_empty() {
        let clock = this.other("gateway.run_notifications:time.monotonic");
        let start = (this, results, processes, clock);
        let delivery = this
            .other(LEDGER)
            .later("start_async_delivery", start)
            .await?;
        let kept = this.later("_retain_background_task", [&delivery]).await?;
        this.set(DELIVERY, kept).await?;
        if let Some(delivery) = delivery {
            wait_for(this, &delivery, a_moment(this).await?).await?;
        }
    }
    Ok(())
}
