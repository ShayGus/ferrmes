//! A message of a chat app comes in. The app waits here until the queue has it, and then for the answer.

use serde_json::{Value, json};

use super::{delete_own, own, set};
use crate::gateway::{
    busy::{Step, fields, storage},
    commands::step::is_a,
    delivery::objects::{shown, translated},
    rules::{Call, HermesError, Rule, live::Live, macros::flow, values::is_word},
};

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

/// The words of Hermes for the content of a message. Only these come into the chat. From Hermes (MIT, see
/// test-kit/HERMES-LICENSE), as the texts below.
const CONTENT: [&str; 12] = [
    "text",
    "auto_skill",
    "channel_prompt",
    "channel_context",
    "reply_expected",
    "media_urls",
    "media_types",
    "media_text_inlined",
    "media_types_length",
    "media_text_inlined_length",
    "media_filenames",
    "media_filenames_length",
];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress:admit_message", |call| async {
        admit(call).await
    }),
    flow!(
        "gateway.session_ingress:_redelivered_unknown",
        |call| async {
            // The turn of this message is lost. A chat hears of it one time.
            let owner = Live::argument(call, "authority");
            let receipt = Live::argument(call, "receipt");
            let near = receipt.part("ref").await?;
            let settle =
                owner.other("gateway.session_unattended_unknown:settle_unattended_unknown");
            if settle.says("", (&owner, &near)).await? {
                return Ok(None);
            }
            let id: Value = receipt.field("admission_id").await?;
            let named = json!({"admission_id": id});
            let Some(now) = owner
                .given("admissions")
                .make_named("get", (), named)
                .await?
            else {
                return Ok(None);
            };
            let (state, turn): (Value, Value) = fields(&now, &["status", "generation"]).await?;
            let asked: Value = Live::argument(call, "row").field("generation").await?;
            if !is_word(&state, "unknown") || turn != asked {
                return Ok(None);
            }
            own(&owner, "pause_notice")
                .make("", (&owner, near, "unknown_execution"))
                .await
        }
    ),
    flow!(
        "gateway.session_ingress:pause_notice",
        |call, reason: String| async { notice(call, &reason).await }
    ),
];

async fn admit(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let event = Live::argument(call, "event");
    // The work of the chat starts in this task, and it must not get these two.
    let accepted = own(&owner, "busy_acceptance").later("get", ()).await?;
    let committed = own(&owner, "busy_commit").later("get", ()).await?;
    set(&owner, "busy_acceptance", Value::Null).await?;
    set(&owner, "busy_commit", Value::Null).await?;
    let waits = owner.other("gateway.session_authority:messaging_admission");
    let mark = accepted
        .as_ref()
        .map_or(json!(true), |accepted| json!(accepted));
    let token = waits.part_of("set", [mark]).await?;
    let work = async {
        let receipt = owner.part_of("admit_native", [&event]).await?;
        settle(committed.as_ref()).await?;
        Ok(receipt)
    };
    let receipt = match work.await {
        Err(error) if is_a(&owner, &error, REFUSED).await? => {
            Err(refused(&owner, &event, error).await)
        }
        receipt => Ok(receipt),
    };
    waits.call::<()>("reset", [token]).await?;
    let receipt = match receipt {
        Ok(receipt) => receipt?,
        Err(answer) => return answer,
    };
    let (state, id): (Value, Value) = fields(&receipt, &["status", "admission_id"]).await?;
    if is_word(&state, "terminal") {
        return Ok(Value::Null);
    }
    owner.call::<()>("native_waiters.add", [&id]).await?;
    let now = own(&owner, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let new = now.later("create_future", ()).await?;
    let waiter = owner.later("waiters.setdefault", (&id, new)).await?;
    let Some(waiter) = waiter else {
        return Ok(Value::Null);
    };
    let adopters = own(&owner, "_marker_adopters")
        .part_of("", [&owner])
        .await?;
    if event.known_field::<Value>("_turn_marker_handoff").await? == Some(json!(true)) {
        // The app that sends the answer removes the mark of the turn after the answer is safe.
        adopters.put("", &id, &event).await?;
    }
    // The turn can be over before this comes here.
    let rows = storage(&owner).await?.part("admissions").await?;
    let named = json!({"admission_id": id});
    let row = rows.make_named("get", (), named.clone()).await?;
    let (state, outcome): (Value, Value) = match &row {
        Some(row) => fields(row, &["status", "outcome"]).await?,
        None => ("terminal".into(), Value::Null),
    };
    let known = (&event, &id, &state, outcome);
    own(&owner, "note_busy_admitted")
        .call::<Value>("", known)
        .await?;
    let is_over = is_word(&state, "terminal");
    if is_over || is_word(&state, "unknown") {
        owner.call::<()>("native_waiters.discard", [&id]).await?;
        delete_own(&owner.part("waiters").await?, &id, &waiter).await?;
        delete_own(&adopters, &id, &event).await?;
        if is_over {
            return Ok(Value::Null);
        }
        let known = (&owner, rows, receipt, row);
        let answer = own(&owner, "_redelivered_unknown").make("", known).await?;
        return Ok(json!(answer));
    }
    settle(accepted.as_ref()).await?;
    let answer = own(&owner, "asyncio.shield").make("", [waiter]).await;
    let answer = match answer {
        Err(error) if is_a(&owner, &error, REFUSED).await? => async {
            let why = shown(error.field("reason"));
            if let Some(row) = rows.make_named("get", (), named).await? {
                if is_word(&row.field("status").await?, "terminal") {
                    return Ok(json!(format!(
                        "⚠️ Hermes did not answer this message ({why}): the conversation it was queued for moved, \
                         so it was dropped. Send it again to continue."
                    )));
                }
                own(&owner, "note_busy_parked").call::<Value>("", [&event]).await?;
            }
            let known = (&owner, receipt.part("ref").await?, why);
            Ok(json!(own(&owner, "pause_notice").make("", known).await?))
        }
        .await,
        answer => answer.map(|answer| json!(answer)),
    };
    delete_own(&adopters, &id, &event).await?;
    answer
}

/// Tells a future that it is done, when it still waits.
async fn settle(future: Option<&Live<'_>>) -> Step<()> {
    if let Some(future) = future
        && !future.call::<bool>("done", ()).await?
    {
        future.call::<()>("set_result", [Value::Null]).await?;
    }
    Ok(())
}

/// The answer to a message that did not come into the queue.
async fn refused(owner: &Live<'_>, event: &Live<'_>, error: HermesError) -> Step<Value> {
    let field = error.field("field").as_str().unwrap_or_default();
    let has_field = !error.field("field").is_null() && !field.is_empty();
    match error.field("reason").as_str().unwrap_or_default() {
        // A `/stop` or a `/new` came after the message.
        "stale_generation" if field == "route" => Ok(Value::Null),
        "invalid_params" if has_field => {
            let what = if CONTENT.contains(&field) {
                format!("invalid_params: {field}")
            } else {
                "invalid_params".to_owned()
            };
            Ok(json!(format!(
                "⚠️ Hermes refused this message ({what}), so it was not saved or answered. Ask the operator to check \
                 gateway.log."
            )))
        }
        "runtime_draining" if owner.is_on("runner._draining").await? => {
            let action: Value = owner.call("runner._status_action_gerund", ()).await?;
            let text = "gateway.busy.drain_rejected_new_work";
            Ok(json!(
                translated(owner, text, json!({"action": action})).await?
            ))
        }
        "admission_conflict" if is_known_id(owner, field).await? => {
            let id = event
                .known_field::<Value>("message_id")
                .await?
                .unwrap_or_default();
            let id = shown(&id);
            tracing::warn!(
                "Native message {id} refused: its id is already admitted with other content"
            );
            Ok(json!(own(owner, "ALREADY_ADMITTED_REPLY")))
        }
        "queue_full" => Ok(json!(own(owner, "QUEUE_FULL_REPLY"))),
        _ => Err(error),
    }
}

/// Whether the refusal says that another message already has this id.
async fn is_known_id(owner: &Live<'_>, field: &str) -> Step<bool> {
    let known = owner.other("persistence.authority.vocabulary:ADMITTED_REQUEST_CONFLICT");
    Ok(known.call::<Value>("__getitem__", ["field"]).await? == field)
}

/// The text for a chat whose messages wait. A chat gets it one time, and again after some minutes when only the person
/// can end the wait. The texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).
async fn notice(call: &Call, reason: &str) -> Step<Option<String>> {
    let owner = Live::argument(call, "authority");
    let session: Value = Live::argument(call, "ref").field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [session]).await?;
    let now: f64 = own(&owner, "time.monotonic").call("", ()).await?;
    if live.is_on("pause_notified").await? {
        let passes = own(&owner, "_TRANSIENT_PAUSE_REASONS");
        if passes.call("__contains__", [reason]).await? {
            return Ok(None);
        }
        let last: f64 = live.field("pause_notified_at").await?;
        let wait = own(&owner, "_PAUSE_RENOTIFY_INTERVAL_SECONDS");
        if now - last < wait.call::<f64>("__float__", ()).await? {
            return Ok(None);
        }
    }
    live.set("pause_notified_at", now).await?;
    Ok(Some(match reason {
        "runtime_draining" => {
            "⏳ Hermes is restarting — your message is saved and will be answered when it is back.".to_owned()
        }
        "session_busy" => "⏳ Your message is saved and will be answered when the work running in this conversation \
                           finishes."
            .to_owned(),
        "unknown_execution" => {
            let app = live.known_field::<Value>("source.platform.value").await?;
            // Slack has only the command `/hermes`.
            let is_slack = app.is_some_and(|app| app == "slack");
            let discard = if is_slack { "/hermes discard" } else { "/discard" };
            format!(
                "⏸️ This conversation is paused: a previous turn did not finish when Hermes restarted, and only you \
                 know whether to send it again. Your message is saved. Send {discard} to drop the lost turn and \
                 continue (it is not re-run), or /reset to start a fresh conversation."
            )
        }
        reason => format!(
            "⏸️ This conversation is paused: a queued message could not be re-authorized ({reason}). Your message is \
             saved but will not be answered here. Send /reset to start a fresh conversation, or ask the operator to \
             resume this one."
        ),
    }))
}
