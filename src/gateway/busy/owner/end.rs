//! The end of a turn that nobody knows about, because the gateway stopped while it ran.

use serde_json::{Value, json};

use super::{admitted_row, bring_back, open_chat, row_of, rows_of, written};
use crate::gateway::{
    busy::{Step, partial, session_of, storage, values},
    rules::{Call, Rule, live::Live, macros::flow, values::is_true},
};

const RECOVERY: &str = "gateway.session_settlement_recovery";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority.resolve_unknown",
        |call| async {
            let owner = Live::argument(call, "self");
            let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
            let id = owner.given("admission_id");
            owner
                .call::<()>("authorize", (&actor, &near, "session:control"))
                .await?;
            owner.make("receipt", (actor, &near, &id)).await?;
            let known = (near, id, owner.given("generation"));
            owner.make("resolve_unknown_as_owner", known).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.resolve_unknown_as_owner",
        |call, admission_id: Value| async { resolve(call, admission_id).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._resolved_unknown",
        |call, requested: Value| async { resolved(call, &requested).await }
    )
    .keeps(&["group", "captured"]),
];

/// The answer in the result of a turn, or an empty text.
async fn answer_of(captured: &Live<'_>) -> Step<Value> {
    let result = captured.part_of("__getitem__", ["result"]).await?;
    let answer = result.make("get", ["final_response"]).await?;
    Ok(match answer {
        Some(answer) if answer.is_true().await? => json!(answer),
        _ => json!(""),
    })
}

/// Ends the turn. When this gateway still has its result, the result counts.
async fn resolve(call: &Call, asked: Value) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let turn = owner.given("generation");
    let store = storage(&owner).await?;
    let group = owner.other("gateway.session_queue_batch:unknown_group");
    let group = group.part_of("", (&store, &near, &asked, &turn)).await?;
    let first = if group.is_true().await? {
        group.make("__getitem__", [0]).await?
    } else {
        None
    };
    let id = match &first {
        Some(first) => first.field("admission_id").await?,
        None => asked.clone(),
    };
    let captured = owner.make("pending_results.get", [&id]).await?;
    let mut prepared = None;
    if let (Some(captured), Some(first)) = (&captured, &first) {
        let row = row_of(first).await?;
        let prepare = owner.other("gateway.session_results:prepare_result");
        let known = (row, answer_of(captured).await?, "completed", captured);
        prepared = Some(prepare.part_of("", known).await?);
    }
    let result = match &prepared {
        Some(prepared) => {
            let mut parts = Vec::new();
            for index in 0..prepared.length().await? {
                parts.push(prepared.item(index).await?);
            }
            let result = owner.other("persistence.authority.admissions:CapturedResult");
            Some(result.part_of("", parts).await?)
        }
        None => None,
    };
    let named = json!({
        "epoch": owner.field::<Value>("epoch").await?, "admission_id": id, "generation": turn,
        "captured": result, "notice": owner.given("notice"),
        "owner_settle": owner.given("owner_settle"),
    });
    // The end of the turn and the end of its text in the conversation are one write.
    let write = store.part("admissions.resolve_unknown").await?;
    let write = partial(&owner, [write], named).await?;
    let then = owner.part("_resolved_unknown").await?;
    let named = json!({"on_commit": owner.given("on_commit")});
    let then = partial(
        &owner,
        (then, near, asked, group, prepared, captured),
        named,
    )
    .await?;
    written(&owner, write, json!({"then": then})).await
}

async fn resolved<'a>(call: &'a Call, asked: &Value) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let record = Live::argument(call, "record");
    if let Some(on_commit) = Live::optional(call, "on_commit") {
        on_commit.call::<Value>("", [&record]).await?;
    }
    let id: Value = record.field("admission_id").await?;
    let mut row = row_of(&record).await?;
    let group = Live::argument(call, "group");
    if group.length().await? > 1 {
        let compile = owner.other("gateway.session_queue_batch:compile_claim");
        row = compile.part_of("", (row, rows_of(&group).await?)).await?;
    }
    let store = storage(&owner).await?;
    let place: Value = owner.call("physical_target", [&near]).await?;
    let replies = owner.other("gateway.session_authority:reconcile_local_replies");
    owner
        .function::<Value>("asyncio:to_thread", (replies, &store, place))
        .await?;
    owner
        .make("pending_results.pop", (&id, Value::Null))
        .await?;
    let session = session_of(&near).await?;
    let mut live = owner.make("sessions.get", [&session]).await?;
    if live.is_none() {
        // The chat was put away after the write. The answer must still come to its viewers.
        bring_back(&owner, &session).await?;
        live = owner.make("sessions.get", [&session]).await?;
    }
    let mut runs = false;
    if let Some(live) = &live {
        let now: Value = live
            .call("event_stream.execution.get", ["admission_id"])
            .await?;
        runs = now == id;
        let turn: Value = record.field("generation").await?;
        live.call::<Value>("controls.settle_restored", (&session, turn))
            .await?;
    }
    if runs {
        let hand = format!("{RECOVERY}:hand_collection_to_drain");
        owner.function::<Value>(&hand, (&owner, &id)).await?;
    } else {
        let done = deliver(&owner, &near, &row, &id).await;
        let release = format!("{RECOVERY}:release_media_after_delivery");
        owner.function::<Value>(&release, (&owner, &row)).await?;
        done?;
    }
    owner.call::<Value>("_publish_pending", [&near]).await?;
    owner.call::<Value>("_schedule", [near]).await?;
    if *asked != id {
        return owner
            .make("_receipt", [admitted_row(&store, asked).await?])
            .await;
    }
    owner.make("_receipt", [row]).await
}

/// Gives the answer to the viewers and to the caller that waits for it.
async fn deliver(owner: &Live<'_>, near: &Live<'_>, row: &Live<'_>, id: &Value) -> Step<()> {
    let [epoch]: [Value; 1] = values(row, &["owner_epoch"]).await?;
    let is_own =
        owner.given_or_none("prepared").is_some() && epoch == owner.field::<Value>("epoch").await?;
    if is_own && let Some(captured) = owner.given_or_none("captured") {
        // A full disk can have ended the turn for its viewers with this answer.
        let is_shown: Value = captured.call("get", ["shown"]).await?;
        if !is_true(&is_shown) {
            let live = open_chat(owner, &session_of(near).await?).await?;
            let publish = format!("{RECOVERY}:_publish_completion");
            let answer = answer_of(&captured).await?;
            let known = (owner, &live, near, row, row, answer, &captured);
            let work = owner.function::<Value>(&publish, known);
            live.hold("event_stream.lock", work).await?;
        }
    }
    let deliver = owner.other("gateway.session_ingress:deliver_resolved");
    deliver
        .call_named::<Value>("", (owner, id), json!({"owed": is_own}))
        .await
        .map(drop)
}
