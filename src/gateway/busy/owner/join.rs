//! A client that comes to look at a chat, and that goes away again.

use serde_json::{Value, json};

use super::open_chat;
use crate::gateway::{
    busy::{NONE, Step, add_to, fields, partial, session_of, storage, tracked_write, values},
    commands::step::refusal,
    delivery::objects::in_thread,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Tuple, is_true, is_word},
    },
};

const READS: &str = "gateway.session_authority:READ_THEN_LOCK_READS";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.attach",
        |call, history: Value| async { attach(call, is_true(&history)).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._read_attach",
        |call, history: Value| async { read(call, is_true(&history)).await }
    )
    .keeps(&["prepared"]),
    flow!(
        "gateway.session_authority:SessionAuthority._join_viewer",
        |call| async { join(call).await }
    )
    .keeps(&["history", "pending", "restored"]),
    flow!(
        "gateway.session_authority:SessionAuthority._retire_overflowed",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "self");
            let door = Live::argument(call, "transport");
            let live = open_chat(&owner, &session_id).await?;
            for (key, member) in members(&live).await? {
                let id: Value = member.field("transport_id").await?;
                if let Some(own) = owner.make("events.get", [id]).await?
                    && own.same(&door).await?
                {
                    live.call::<()>("subscribers.__delitem__", [key]).await?;
                }
            }
            let detached = "gateway.session_presence:detached";
            owner
                .function::<Value>(detached, (&owner, door, session_id))
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.detach",
        |call, subscription_id: Value| async { detach(call, &subscription_id).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._receipt",
        |call| async {
            let owner = Live::argument(call, "self");
            let row = Live::argument(call, "row");
            let parts = receipt(&owner, &row).await?;
            owner.other(RECEIPT).part_of("", parts).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_authority:SessionAuthority._pending_receipt",
        |call| async { waiting(&Live::argument(call, "self"), &Live::argument(call, "row")).await }
    )
    .keeps(&["row"]),
];

const RECEIPT: &str = "gateway.session_contract:AdmissionReceipt";

/// The clients that look at a chat.
async fn members<'a>(live: &Live<'a>) -> Step<Vec<(Value, Live<'a>)>> {
    let all = live.part("subscribers").await?;
    let keys: Vec<Value> = all.function("builtins:list", [&all]).await?;
    let mut members = Vec::new();
    for key in keys {
        let member = all.part_of("__getitem__", [&key]).await?;
        members.push((key, member));
    }
    Ok(members)
}

async fn attach(call: &Call, has_history: bool) -> Step<Live<'_>> {
    let owner = Live::argument(call, "self");
    let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
    let session = session_of(&near).await?;
    let may = (&actor, &near, "session:read");
    owner.call::<()>("authorize", &may).await?;
    let mut prepared = None;
    if has_history {
        let prepare = "gateway.session_local_recovery:prepare_history";
        prepared = owner.made_by(prepare, (&owner, &near)).await?;
    } else {
        let target = owner.other("gateway.session_local_recovery:transcript_target");
        let target = partial(&owner, (target, &owner, &near), json!({})).await?;
        owner
            .call::<Value>("unless_deleted", (&near, target))
            .await?;
    }
    let count: usize = owner.other(READS).call("__int__", ()).await?;
    for _ in 0..count {
        // Each wait can end with a chat that somebody deleted.
        owner.call::<()>("authorize", &may).await?;
        let live = open_chat(&owner, &session).await?;
        let mark: Value = live.call("event_stream.durable_watermark", ()).await?;
        let read = owner.part("_read_attach").await?;
        let known = (read, &near, &live, has_history, &prepared);
        let facts = storage(&owner).await?.part_of("aio.call", known).await?;
        // No wait between this one and the join: a new program could be about to delete the empty chat.
        let keep = "gateway.session_onboarding:keep_from_discard";
        if owner.other(keep).says("", (&owner, &session)).await? {
            continue;
        }
        match owner.make("sessions.get", [&session]).await? {
            Some(now) if now.same(&live).await? => {}
            _ => continue,
        }
        owner.call::<()>("authorize", &may).await?;
        let work = async {
            if live
                .call::<Value>("event_stream.durable_watermark", ())
                .await?
                != mark
            {
                return Ok(None);
            }
            let replay = Live::optional(call, "replay_from");
            let mut known = vec![json!(actor), json!(near), json!(live), json!(replay)];
            for index in 0..facts.length().await? {
                known.push(json!(facts.item(index).await?));
            }
            owner.make("_join_viewer", known).await
        };
        let Some(joined) = live.hold("event_stream.lock", work).await? else {
            continue;
        };
        let cancel = owner.other("gateway.session_viewer_close:cancel_persisted_close");
        let store = storage(&owner).await?;
        store
            .call::<Value>("aio.call", (cancel, &owner, &session))
            .await?;
        let ask = "gateway.session_deferred_pick:reask_on_attach";
        owner.function::<Value>(ask, (&owner, near, live)).await?;
        return Ok(joined);
    }
    let class = "gateway.session_events:Overtaken";
    let late = HermesError::made(class, &owner.other(class).part_of("", ()).await?);
    Err(refusal("storage_unavailable").because(&late))
}

/// Reads all that the client needs from the database, in a thread. The chat goes on at the same time, so the caller
/// checks that nothing new came.
async fn read(call: &Call, has_history: bool) -> Step<Value> {
    let owner = Live::argument(call, "self");
    let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
    let handle = owner.part_of("_handle", [&near]).await?;
    let rows = "gateway.session_queued_controls:pending_rows";
    let rows = owner.other(rows).part_of("", (&owner, &near)).await?;
    let (mut pending, mut lost) = (Vec::new(), Vec::new());
    for row in rows.items().await? {
        let receipt = owner.part_of("_pending_receipt", [row]).await?;
        let (status, turn): (Value, Value) =
            fields(&receipt, &["status", "execution_generation"]).await?;
        if is_word(&status, "unknown") && !lost.contains(&turn) {
            lost.push(turn);
        }
        pending.push(receipt);
    }
    let session = session_of(&near).await?;
    let target = owner.other("gateway.session_local_recovery:stored_transcript_target");
    let target = partial(&owner, (target, &owner, &near, &live), json!({})).await?;
    let target: Value = owner.call("unless_deleted", (&near, target)).await?;
    let mut restored = Vec::new();
    if !lost.is_empty() {
        let restore = owner.other("gateway.session_prompt_restore:restored_prompts");
        let lost = json!({"$set": lost});
        restored = restore
            .part_of("", (&owner, session, lost))
            .await?
            .items()
            .await?;
    }
    let (pending, restored) = (Tuple { items: pending }, Tuple { items: restored });
    if !has_history {
        let items = (handle, pending, Tuple { items: NONE }, target, restored);
        return Ok(json!(Tuple { items }));
    }
    let rows = owner.other("gateway.session_local_recovery:local_history");
    let known = (rows, &owner, &near, Live::optional(call, "prepared"));
    let rows = partial(&owner, known, json!({"target": target})).await?;
    let rows = owner.part_of("unless_deleted", (&near, rows)).await?;
    let rows = owner.other("builtins:tuple").part_of("", [rows]).await?;
    let items = (handle, pending, rows, Value::Null, restored);
    Ok(json!(Tuple { items }))
}

/// Adds the client to the chat. The caller holds the lock of the events, so nothing new can come between.
async fn join(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
    let live = Live::argument(call, "live");
    let handle = Live::argument(call, "handle");
    let session = session_of(&near).await?;
    let mut place = None;
    for (key, member) in members(&live).await? {
        if member.function("operator:eq", (&member, &actor)).await? {
            place = Some(key);
            break;
        }
    }
    let place = place.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string().into());
    live.put("subscribers", &place, &actor).await?;
    add_to(&live, "viewer_revision").await?;
    owner
        .call::<Value>("pending_closes.pop", (&session, Value::Null))
        .await?;
    let cancel = "gateway.session_viewer_close:cancel_orphan_close";
    owner.function::<Value>(cancel, (&owner, &session)).await?;
    // The background work of a chat that was closed can start again.
    let allow = "agent.subagents.background:allow_for_session";
    let items = (owner.field::<Value>("profile_id").await?, &session);
    owner.function::<Value>(allow, [Tuple { items }]).await?;
    let door: Value = actor.field("transport_id").await?;
    let events = live.part("event_stream").await?;
    if let Some(door) = owner.make("events.get", [door]).await? {
        if let Some(replay) = Live::optional(call, "replay_from")
            && !events.call::<bool>("fanout.contains", [&door]).await?
        {
            let (epoch, last): (Value, Value) = (replay.value(0).await?, replay.value(1).await?);
            events
                .call::<Value>("catch_up", (&door, epoch, last))
                .await?;
        }
        events.call::<Value>("fanout.attach", [&door]).await?;
        let retire = owner.part("_retire_overflowed").await?;
        let retire = partial(&owner, (retire, &session), json!({})).await?;
        events.set("on_overflow", retire).await?;
        let note = "gateway.session_authority:note_device_connection";
        owner
            .function::<Value>(note, (&owner, &session, door))
            .await?;
    }
    let (state, turn): (Value, Value) =
        fields(&handle, &["execution_state", "execution_generation"]).await?;
    let turn = (state == "running").then_some(turn);
    let mut questions = live
        .part_of("controls.snapshot", (&session, turn))
        .await?
        .items()
        .await?;
    let restored = Live::argument(call, "restored").items().await?;
    for question in &restored {
        let (prompt, turn): (Value, Value) =
            values(question, &["prompt_id", "execution_generation"]).await?;
        live.put("controls.restored", prompt, turn).await?;
    }
    questions.extend(restored);
    let mark: Tuple<(Value, Value)> = events.call("watermark", ()).await?;
    let (epoch, last) = mark.items;
    let items = questions;
    let known = (
        place,
        handle,
        epoch,
        last,
        Live::argument(call, "history"),
        Live::argument(call, "pending"),
        Tuple { items },
    );
    let named = json!({"transcript_target": owner.given("target")});
    let snapshot = owner.other("gateway.session_contract:SubscriptionSnapshot");
    snapshot.make_named("", known, named).await
}

async fn detach(call: &Call, key: &Value) -> Step<()> {
    let owner = Live::argument(call, "self");
    let actor = Live::argument(call, "actor");
    let chats = owner.part("sessions").await?;
    let ids: Vec<Value> = owner.function("builtins:list", [&chats]).await?;
    let mut found = None;
    for id in ids {
        let live = open_chat(&owner, &id).await?;
        if live.call("subscribers.__contains__", [key]).await? {
            found = Some((id, live));
            break;
        }
    }
    let Some((session, live)) = found else {
        return Err(refusal("not_found"));
    };
    let member = live.part_of("subscribers.__getitem__", [key]).await?;
    if !owner
        .function::<bool>("operator:eq", (member, &actor))
        .await?
    {
        return Err(refusal("permission_denied"));
    }
    live.call::<()>("subscribers.__delitem__", [key]).await?;
    let door: Value = actor.field("transport_id").await?;
    if let Some(door) = owner.make("events.get", [door]).await? {
        live.call::<Value>("event_stream.fanout.detach", [&door])
            .await?;
        let detached = "gateway.session_presence:detached";
        owner
            .function::<Value>(detached, (&owner, door, &session))
            .await?;
    }
    if live.is_on("subscribers").await? {
        return Ok(());
    }
    // The chat has no client, but its close is not decided yet. So nothing may put it away now.
    add_to(&live, "detaching").await?;
    let release = "gateway.session_local_mcp:release_editor_mcp";
    let done = in_thread::<Value>(call, release, json!([owner, [&session]])).await;
    let count: i64 = live.field("detaching").await?;
    live.set("detaching", count - 1).await?;
    done?;
    let reason: Value = call.get("end_reason").unwrap_or_default();
    if is_true(&reason) {
        let close = owner.other("gateway.session_viewer_close:close_viewer_session");
        let named = json!({"reset_to": owner.given("reset_to")});
        return close
            .call_named::<Value>("", (&owner, session, reason), named)
            .await
            .map(drop);
    }
    let end = owner.other("gateway.session_acp_lifecycle:end_idle_acp_session");
    let end = partial(&owner, (end, &owner, &session), json!({})).await?;
    let reopen = owner.other("gateway.session_acp_lifecycle:reopen_if_reattached");
    let reopen = partial(&owner, (reopen, &owner, &session), json!({})).await?;
    tracked_write::<Value>(&owner, end, json!({"then": reopen})).await?;
    if call
        .get("orphaned")
        .is_some_and(|is_lost: Value| is_true(&is_lost))
    {
        // The connection broke. A client that goes away with a goodbye can come back later.
        let arm = "gateway.session_viewer_close:arm_detached_orphan_close";
        owner.function::<Value>(arm, (&owner, session)).await?;
    }
    Ok(())
}

/// The fields of the receipt of a message, in their order.
async fn receipt(owner: &Live<'_>, row: &Live<'_>) -> Step<Vec<Value>> {
    let names = [
        "admission_id",
        "target_session_id",
        "seq",
        "status",
        "outcome",
        "owner_epoch",
        "generation",
    ];
    let [id, session, place, mut status, mut outcome, mut epoch, turn]: [Value; 7] =
        values(row, &names).await?;
    if is_added(owner, &outcome).await? {
        // It goes into the running turn, so it reads as a part of that turn.
        (status, outcome) = ("started".into(), Value::Null);
    }
    if !is_true(&epoch) {
        epoch = owner.field("epoch").await?;
    }
    let near = super::near_of(owner, &session).await?;
    Ok(vec![id, json!(near), place, status, outcome, epoch, turn])
}

/// Whether the message is on its way into the running turn.
async fn is_added(owner: &Live<'_>, outcome: &Value) -> Step<bool> {
    let mark = owner.other("gateway.session_authority:STEERING");
    owner.function("operator:eq", (outcome, mark)).await
}

/// A message that waits, for the clients. They get its text, and nothing about who may send it or where it came from.
async fn waiting<'a>(owner: &Live<'a>, row: &Live<'a>) -> Step<Live<'a>> {
    let receipt = owner.part_of("_receipt", [row]).await?;
    let mut fields: Dict = owner.function("builtins:vars", [receipt]).await?;
    let (payload, id, outcome, hold): (Dict, Value, Value, Value) =
        values(row, &["payload", "request_id", "outcome", "detached_hold"]).await?;
    let part = |name| payload.0.get(name).filter(|part| is_true(part));
    let native = part("native_text_v1");
    let text = match payload.0.get("text") {
        Some(text) if !text.is_null() => text.clone(),
        _ => {
            let event = native.and_then(|native| native.get("event"));
            event
                .and_then(|event| event.get("text"))
                .cloned()
                .unwrap_or_else(|| "".into())
        }
    };
    let is_automatic = part("local_automation_v1").is_some()
        || native
            .and_then(|native| native.get("automation"))
            .is_some_and(is_true);
    let controls = "gateway.session_queued_controls:queued_controls";
    let controls = owner.made_by(controls, (owner, row)).await?;
    let more = json!({
        "input_id": id, "text": text, "controls": controls,
        "steering": is_added(owner, &outcome).await?,
        "client": part("surface_v1").and_then(|surface| surface.get("client")),
        "automation": is_automatic,
        "display_kind": part("display_v1").and_then(|display| display.get("kind")),
        "detached_hold": hold,
    });
    if let Value::Object(more) = more {
        fields.0.extend(more);
    }
    let class = owner.other("gateway.session_contract:PendingAdmission");
    class.part_of_named("", (), fields.0.into()).await
}
