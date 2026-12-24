//! A question of the agent to the person, with buttons for the answers. It is all of
//! `gateway/run_turn_runner_clarify_delivery.py` of Hermes.
//!
//! The turn waits for the answer in its own thread. When the card cannot go out, the question goes out as a text, and
//! when that fails too, the turn goes on at once.

use serde_json::{Value, json};

use super::{
    Result,
    approval_notice::is_current,
    caught,
    python_text::is_blank,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{AnyText, Object, Tuple},
};

const NOT_SENT: &str = "[clarify prompt could not be delivered]";
const REFUSED: &str = "[clarify prompt could not be delivered: destination refused]";
/// The mark of a card that did not go out, because nobody waited for the answer any more.
const WITHDRAWN: &str = "clarify_withdrawn";
const WINDOW: &str = "gateway.run_turn_runner_clarify_delivery:SEND_ACK_WINDOW";
const SEND: &str = "gateway.run_turn_runner_clarify_delivery:clarify_context_sink.<locals>.send";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_runner_clarify_delivery:text_fallback_coro",
        &[],
        |call, send_kwargs: serde_json::Map<String, Value>| async {
            const BASE: &str = "gateway.platforms.base:BasePlatformAdapter";
            let adapter = Live::argument(call, "adapter");
            if !adapter.is_one_of(&[BASE]).await? {
                return Ok(None);
            }
            let own = adapter.part("__class__.send_clarify").await?;
            let send = Live::name(call, BASE).part("send_clarify").await?;
            if own.same(&send).await? {
                return Ok(None);
            }
            let mut named = send_kwargs;
            let metadata = named.shift_remove("metadata").filter(is_true);
            let mut metadata = metadata.unwrap_or_else(|| json!({}));
            // A phone must ring for a question, also when it is silent for other messages.
            metadata["is_approval_prompt"] = true.into();
            named.insert("metadata".to_owned(), metadata);
            send.make_named("", json!([adapter]), named.into()).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_abort_for_outcome",
        &[],
        |call, outcome: String, session_key: Value| async {
            let questions = Live::argument(call, "clarify_mod");
            end_for(&questions, &outcome, &session_key).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_clarify_send_disposition",
        &[WINDOW],
        |call, session_key: Value| async {
            let sent = Live::argument(call, "fut");
            let outcome = outcome(&sent, window(call)).await?;
            let questions = Live::argument(call, "clarify_mod");
            end_for(&questions, &outcome, &session_key).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_clarify_send_then_wait",
        &[WINDOW],
        |call, clarify_id: Value, session_key: Value| async {
            let (answer, is_answered) = wait(call, &clarify_id, &session_key).await?;
            Ok(Tuple {
                items: (answer, is_answered),
            })
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.set("undeliverable", Value::Null).await?;
            this.set("_armed", false).await?;
            for name in ["clarify_id", "session_key", "clarify_mod", "fallback"] {
                this.set(&format!("_{name}"), Object::argument(name))
                    .await?;
            }
            let sent = Live::argument(call, "fut");
            if is_done(&sent).await? == Some(false) {
                this.set("_armed", true).await?;
                let next = this.part("_on_card_done").await?;
                let _: Value = sent.call("add_done_callback", json!([next])).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch.disarm",
        &[],
        |call| async { Live::argument(call, "self").set("_armed", false).await }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch._outcome",
        &[],
        |call| async { outcome(&Live::argument(call, "fut"), 0.into()).await }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch._on_card_done",
        &[],
        |call| after_card(call)
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch._on_fallback_done",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if !this.field::<bool>("_armed").await? {
                return Ok(());
            }
            let sent = Live::argument(call, "fut");
            if outcome(&sent, 0.into()).await? == "sent" {
                let AnyText(id) = this.field("_clarify_id").await?;
                tracing::info!(
                    "Clarify card undeliverable; plain-text prompt sent instead (id={id})"
                );
                return Ok(());
            }
            release(&this, NOT_SENT).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch._release",
        &[],
        |call, notice: String| async { release(&Live::argument(call, "self"), &notice).await }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:_withdrawn",
        &[],
        |call| async {
            match Live::argument(call, "fut").child("").await? {
                Some(sent) => is_withdrawn(&sent).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:withdrawn_result",
        &[],
        |call| async {
            let result = json!({
                "success": false,
                "error": "clarify prompt withdrawn before posting",
                "raw_response": {WITHDRAWN: true},
            });
            let class = Live::name(call, "gateway.platforms.base:SendResult");
            class.make_named("", json!([]), result).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:deliver_clarify",
        &[],
        |call| async {
            let runner = Live::argument(call, "runner");
            // Without a limit it only waits for the end of the work.
            let wait = runner.other("asyncio:wait_for");
            let result = wait.part_of("", (runner.given("send"), ())).await?;
            let owner: Option<Tuple<(Object, Value, Value)>> =
                runner.field("_approval_owner").await?;
            let (Some(owner), true) = (owner, is_true(&result.field("success").await?)) else {
                return Ok(result);
            };
            let timeout = Live::name(call, "gateway.local_viewer_events:prompt_timeout_s");
            let timeout: Value = timeout.call("", json!([runner, "clarify"])).await?;
            let (_, session, generation) = owner.items;
            let entry = json!([session, generation, Live::argument(call, "entry")]);
            let owner = runner.part("_approval_owner").await?;
            let owner = owner.part_of("__getitem__", json!([0])).await?;
            let named = json!({"timeout_s": timeout});
            let _: Value = owner.call_named("register_clarify", entry, named).await?;
            Ok(result)
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:clarify_card_still_wanted",
        &[],
        |call| async {
            if !is_current(&Live::argument(call, "runner")).await? {
                return Ok(false);
            }
            let Some(entry) = Live::argument(call, "entry").child("").await? else {
                return Ok(true);
            };
            if !is_true(&entry.call("event.is_set", json!([])).await?) {
                return Ok(true);
            }
            let cancelled = Live::name(call, "approval.clarify_gateway:CANCELLED");
            let answer: Value = entry.field("response").await?;
            Ok(answer != cancelled.field::<Value>("").await?)
        }
    ),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:clarify_context_sink",
        &[],
        |call| async {
            let runner = Live::argument(call, "runner");
            let is_local = Live::name(call, "gateway.run_turn_progress:local_viewer_turn");
            if is_true(&is_local.call("", json!([runner])).await?) {
                return Ok(None);
            }
            let known = json!({"runner": runner});
            runner.callback(SEND, known, &["text"]).await
        }
    ),
    inner!(SEND, &[WINDOW], |call, text: AnyText| async {
        let is_shown = call.get::<Value>("already_streamed");
        if is_shown.as_ref().is_some_and(is_true) || is_blank(&text.0) {
            return Ok(());
        }
        explain(call).await
    }),
    flow!(
        "gateway.run_turn_runner_clarify_delivery:await_clarify_context",
        &[WINDOW],
        |call| wait_for_explanation(call)
    ),
];

/// How long a message can take until nobody knows whether it arrived.
fn window(call: &Call) -> Value {
    call.need(WINDOW).unwrap_or_default()
}

/// What happened to a message: `sent`, `failed`, `declined` or `ambiguous`.
async fn outcome(sent: &Live<'_>, wait: Value) -> Result<String> {
    let outcome = sent.other("gateway.run:_approval_send_outcome");
    let named = json!({"timeout": wait});
    outcome.call_named("", json!([sent]), named).await
}

/// `None` when the object is no message on its way.
async fn is_done(sent: &Live<'_>) -> Result<Option<bool>> {
    Ok(match sent.method("done").await? {
        Some(done) => Some(is_true(&done.call("", json!([])).await?)),
        None => None,
    })
}

/// Whether the card did not go out on purpose.
async fn is_withdrawn(sent: &Live<'_>) -> Result<bool> {
    if is_done(sent).await? != Some(true)
        || is_true(&sent.call("cancelled", json!([])).await?)
        || sent.make("exception", json!([])).await?.is_some()
    {
        return Ok(false);
    }
    let raw = match sent.make("result", json!([])).await? {
        Some(result) => result.known_field::<Value>("raw_response").await?,
        None => None,
    };
    let raw = raw.as_ref().and_then(dictionary);
    Ok(raw.and_then(|raw| raw.get(WITHDRAWN)).is_some_and(is_true))
}

/// Ends the question when it cannot arrive any more. Returns the text for the agent.
async fn end_for(
    questions: &Live<'_>,
    outcome: &str,
    session: &Value,
) -> Result<Option<&'static str>> {
    let text = match outcome {
        "declined" => {
            tracing::warn!(
                "Clarify prompt DECLINED by the connector's egress guard; clearing registration"
            );
            REFUSED
        }
        "failed" => {
            tracing::warn!("Clarify send failed definitively; clearing registration");
            NOT_SENT
        }
        "ambiguous" => {
            tracing::warn!(
                "Clarify prompt send timed out — treating as possibly-delivered (no teardown; the registration stays \
                 armed for a late reply)"
            );
            return Ok(None);
        }
        _ => return Ok(None),
    };
    let _: Value = questions.call("clear_session", json!([session])).await?;
    Ok(Some(text))
}

/// Waits until the question is in the chat, and then for the answer. The second value says whether the person
/// answered, because an answer can look like one of the texts here.
async fn wait(call: &Call, id: &Value, session: &Value) -> Result<(Value, bool)> {
    let questions = Live::argument(call, "clarify_mod");
    let mut sent = Live::argument(call, "fut").child("").await?;
    let mut fallback = Live::argument(call, "fallback").child("").await?;
    let result = async |sent: &Option<Live<'_>>| {
        let outcome = Live::name(call, "gateway.run:_approval_send_outcome");
        let named = json!({"timeout": window(call)});
        outcome.call_named::<String>("", [sent], named).await
    };
    let mut state = result(&sent).await?;
    if state == "failed" {
        if let Some(sent) = &sent
            && is_withdrawn(sent).await?
        {
            let wait = json!({"timeout": 0.01});
            let _: Value = questions
                .call_named("wait_for_response", json!([id]), wait)
                .await?;
            return Ok((questions.field("CANCELLED").await?, false));
        }
        if let Some(fallback) = fallback.take() {
            sent = fallback.make("", json!([])).await?;
            if sent.is_some() {
                state = result(&sent).await?;
            }
            if state == "sent" {
                let id = super::objects::shown(id);
                tracing::info!(
                    "Clarify card undeliverable; plain-text prompt sent instead (id={id})"
                );
            }
        }
    }
    if let Some(text) = end_for(&questions, &state, session).await? {
        return Ok((text.into(), false));
    }
    let watch = Live::name(
        call,
        "gateway.run_turn_runner_clarify_delivery:_LateFailureWatch",
    );
    let known = json!({
        "clarify_id": id,
        "session_key": session,
        "clarify_mod": questions,
        "fallback": fallback,
    });
    let late = watch.make_named("", json!([sent]), known).await?;
    let late = late.ok_or_else(|| HermesError::new("builtins:TypeError", "no watch"))?;
    let timeout: f64 = questions.call("get_clarify_timeout", json!([])).await?;
    let answer: Value = questions
        .call_named(
            "wait_for_response",
            json!([id]),
            json!({"timeout": timeout}),
        )
        .await?;
    let _: Value = late.call("disarm", json!([])).await?;
    let problem: Value = late.field("undeliverable").await?;
    if is_true(&problem) {
        return Ok((problem, false));
    }
    if answer == questions.field::<Value>("CANCELLED").await? {
        return Ok((answer, false));
    }
    if answer.is_null() || answer == "" {
        let minutes = (timeout / 60.0).trunc();
        let text = format!("[user did not respond within {minutes:.0}m]");
        return Ok((text.into(), false));
    }
    Ok((answer, true))
}

/// The card ended after the gateway stopped waiting for it. When it failed, the question goes out as a text.
async fn after_card(call: &Call) -> Result<()> {
    let this = Live::argument(call, "self");
    if !this.field::<bool>("_armed").await? {
        return Ok(());
    }
    let sent = Live::argument(call, "fut");
    let state = outcome(&sent, 0.into()).await?;
    if state == "sent" {
        return Ok(());
    }
    let AnyText(id) = this.field("_clarify_id").await?;
    tracing::warn!("Clarify card send resolved {state} after the ack window (id={id})");
    // The card can be in the chat, so a second question would be wrong.
    if state == "ambiguous" || is_withdrawn(&sent).await? {
        return Ok(());
    }
    if state == "declined" {
        return release(&this, REFUSED).await;
    }
    let sent = match this.child("_fallback").await? {
        Some(fallback) => fallback.make("", json!([])).await?,
        None => None,
    };
    let Some(sent) = sent else {
        return release(&this, NOT_SENT).await;
    };
    let next = this.part("_on_fallback_done").await?;
    let _: Value = sent.call("add_done_callback", json!([next])).await?;
    Ok(())
}

/// Lets the turn go on.
async fn release(watch: &Live<'_>, notice: &str) -> Result<()> {
    watch.set("undeliverable", notice).await?;
    let session: Value = watch.field("_session_key").await?;
    let _: Value = watch
        .call("_clarify_mod.clear_session", json!([session]))
        .await?;
    Ok(())
}

/// Sends the text that the agent wrote before its question, and waits until it is in the chat.
async fn explain(call: &Call) -> Result<()> {
    let runner = Live::argument(call, "runner");
    let context = runner.part("_ctx").await?;
    let Some(adapter) = context.child("_status_adapter").await? else {
        return Ok(());
    };
    if !is_true(&context.call("_run_still_current", json!([])).await?) {
        return Ok(());
    }
    let is_allowed = Live::name(call, "gateway.bot_peer_notices:automatic_notices_allowed");
    let source = context.child("source").await?;
    if !is_true(&is_allowed.call("", json!([source])).await?) {
        return Ok(());
    }
    let chat: Value = context.field("_status_chat_id").await?;
    let metadata: Value = context.field("_status_thread_metadata").await?;
    let interim = Live::name(call, "gateway.run:_interim_metadata");
    let metadata: Value = interim.call("", json!([metadata])).await?;
    let args = json!([chat, Live::argument(call, "text")]);
    let sending = adapter.make_named("send", args, json!({"metadata": metadata}));
    let args = json!([sending.await?, "clarify context send failed to schedule"]);
    let Some(sent) = runner.make("_schedule", args).await? else {
        return Ok(());
    };
    // The card waits for this text too, but both have only one window of time.
    runner.set("_clarify_context_send", &sent).await?;
    let end = now(call).await? + window(call).as_f64().unwrap_or_default();
    runner.set("_clarify_context_deadline", end).await?;
    let wait = json!({"timeout": (end - now(call).await?).max(0.0)});
    let sent = sent.make_named("result", json!([]), wait).await;
    if caught(sent)?.is_err() {
        tracing::warn!("Clarify context could not be sent before the prompt");
    }
    Ok(())
}

async fn now(call: &Call) -> Result<f64> {
    let time = Live::name(call, "gateway.run_turn_runner_clarify_delivery:time");
    time.call("monotonic", json!([])).await
}

/// The card waits for the text before it, but not longer than the window.
async fn wait_for_explanation(call: &Call) -> Result<()> {
    let runner = Live::argument(call, "runner");
    let sent = runner.child("_clarify_context_send").await?;
    runner.set("_clarify_context_send", Value::Null).await?;
    let end: Option<f64> = runner.known_field("_clarify_context_deadline").await?;
    runner.set("_clarify_context_deadline", Value::Null).await?;
    let Some(sent) = sent else { return Ok(()) };
    if is_true(&sent.call("done", json!([])).await?) {
        return Ok(());
    }
    let window = window(call);
    let rest = match end {
        Some(end) => end - now(call).await?,
        None => window.as_f64().unwrap_or_default(),
    };
    let late = || {
        tracing::warn!("Clarify context still sending after {window}s; posting the prompt anyway");
    };
    if rest <= 0.0 {
        late();
        return Ok(());
    }
    // The message goes on when the wait ends.
    let asyncio = Live::name(call, "gateway.run_turn_runner_clarify_delivery:asyncio");
    let waiting = async {
        let sent = asyncio.later("wrap_future", [sent]).await?;
        let sent = asyncio.later("shield", [sent]).await?;
        asyncio.call::<Value>("wait_for", (sent, rest)).await
    };
    match caught(waiting.await)? {
        Err(error) if error.is("builtins:TimeoutError") => late(),
        Err(_) => tracing::debug!("clarify context send failed before the prompt"),
        Ok(_) => {}
    }
    Ok(())
}
