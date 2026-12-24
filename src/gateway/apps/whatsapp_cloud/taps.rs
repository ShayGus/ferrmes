//! What a person chose with a button, for a question that the bot sent before.

use serde_json::{Map, Value, json};

use super::{MODULE, prompts::say};
use crate::gateway::{
    apps::kit::{text_of, word_of},
    commands::step::{Step, except, is_a, log_error},
    python::{integer, quoted, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Truth, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:_interactive_inner",
        &[],
        |call, raw_message: Dict| chosen(&raw_message.0)
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:_optional_module",
        |call, name: String, unavailable_log: String| async {
            let load = Live::name(
                call,
                "plugins.platforms.whatsapp_cloud.adapter:importlib.import_module",
            );
            match load.make("", [name]).await {
                Err(error) if is_a(&load, &error, &["builtins:ImportError"]).await? => {
                    tracing::warn!("{unavailable_log}");
                    Ok(Value::Null)
                }
                module => module.map(|module| json!(module)),
            }
        }
    ),
    app!("_dispatch_interactive_reply", |bot, raw_message: Dict| {
        take(bot, &raw_message.0)
    }),
    app!(
        "_reply_best_effort",
        |bot, to: Value, text: Value, fail_log: String| async {
            match except(bot.call::<Value>("send", (to, text)).await)? {
                Ok(_) => Ok(()),
                Err(error) => log_error(bot, MODULE, "error", &fail_log, &error).await,
            }
        }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._pop_tap_state",
        |call, key: Value, stale_log: String, choice: String, valid: Items<String>| async {
            let state = Live::argument(call, "state");
            let session: Value = state.call("pop", (&key, ())).await?;
            if !is_true(&session) {
                let log = state.other("plugins.platforms.whatsapp_cloud.adapter:logger");
                log.call::<()>("info", (stale_log, key)).await?;
            } else if !valid.0.is_empty() && !valid.0.contains(&choice) {
                state.call::<()>("__setitem__", (key, session)).await?;
                return Ok(Value::Null);
            }
            Ok(session)
        }
    ),
    app!("_refused_tap", |bot, to: Value, requester: Value| async {
        if !is_true(&requester) {
            return Ok(false);
        }
        let words: Value = bot
            .function("gateway.approval_actor:refusal_text", [requester])
            .await?;
        reply(bot, &to, words, "prompt refusal reply").await?;
        Ok(true)
    }),
    app!(
        "_handle_clarify_tap",
        |bot, to: Value, inner: Dict, parts: Items<String>| { answer(bot, to, inner.0, parts.0) }
    ),
    app!(
        "_handle_approval_tap",
        |bot, to: Value, parts: Items<String>| { allow(bot, to, parts.0) }
    ),
    app!(
        "_handle_slash_confirm_tap",
        |bot, to: Value, parts: Items<String>| { confirm(bot, to, parts.0) }
    ),
];

/// The button or the row of a list that the person chose.
pub(super) fn chosen(message: &Map<String, Value>) -> Value {
    let answer = message.get("interactive").unwrap_or(&Value::Null);
    let answers = ["button_reply", "list_reply"].map(|kind| answer.get(kind));
    let answer = answers.into_iter().flatten().find(|answer| is_true(answer));
    answer.cloned().unwrap_or_else(|| json!({}))
}

/// Gives the choice to the one who waits for it. `false` says that nobody does, so the title of the button is a normal
/// message.
async fn take(bot: &Live<'_>, message: &Map<String, Value>) -> Step<bool> {
    let inner = chosen(message);
    let id = inner
        .as_object()
        .map_or_default(|inner| word_of(inner, "id"));
    let sender = word_of(message, "from");
    if id.is_empty() {
        return Ok(false);
    }
    // The person could have lost the right to write after the bot sent the question.
    if sender.is_empty() || !bot.call::<Truth>("_is_dm_allowed", [&sender]).await?.0 {
        let sender = if sender.is_empty() {
            "<unknown>"
        } else {
            &sender
        };
        tracing::warn!(
            "[whatsapp_cloud] Rejected unauthorized interactive tap from {sender} (button_id={})",
            quoted(&id)
        );
        return Ok(true);
    }
    let parts: Vec<_> = id.splitn(3, ':').collect();
    let handler = match parts.as_slice() {
        ["cl", _, _] => "_handle_clarify_tap",
        ["appr", _, _] => "_handle_approval_tap",
        ["sc", _, _] => "_handle_slash_confirm_tap",
        _ => return Ok(false),
    };
    let from = text_of(message.get("from"));
    Ok(bot.call::<Truth>(handler, (from, &inner, &parts)).await?.0)
}

async fn reply(bot: &Live<'_>, to: &Value, words: impl Into<Value>, what: &str) -> Step<()> {
    let line = format!("[whatsapp_cloud] {what} failed");
    bot.call("_reply_best_effort", (to, words.into(), line))
        .await
}

/// Whether the question belongs to another person, who still can answer it.
async fn is_refused(bot: &Live<'_>, to: &Value, requester: Value) -> Step<bool> {
    Ok(bot.call::<Truth>("_refused_tap", (to, requester)).await?.0)
}

async fn module<'a>(bot: &Live<'a>, name: &str, line: &str) -> Step<Option<Live<'a>>> {
    let find = "plugins.platforms.whatsapp_cloud.adapter:_optional_module";
    bot.made_by(find, (name, format!("[whatsapp_cloud] {line}")))
        .await
}

/// The three parts of the number of a button.
fn three(parts: Vec<String>) -> Step<[String; 3]> {
    let wrong = |_| {
        let why = "a button needs three parts";
        HermesError::new("builtins:ValueError", why)
    };
    parts.try_into().map_err(wrong)
}

async fn answer(
    bot: &Live<'_>,
    to: Value,
    inner: Map<String, Value>,
    parts: Vec<String>,
) -> Step<bool> {
    let [_, id, choice] = three(parts)?;
    let extra: Value = json!({"extra": bot.child("config.extra").await?});
    let ask = bot.other("gateway.approval_actor:clarify_refusal");
    let requester = ask.call_named("", (&id, &to), extra).await?;
    if is_refused(bot, &to, requester).await? {
        return Ok(true);
    }
    let state = bot.part("_clarify_state").await?;
    let line = "[whatsapp_cloud] clarify tap with no matching state (clarify_id=%s) — likely stale; falling back to text";
    let session: Value = bot.call("_pop_tap_state", (&state, &id, line)).await?;
    if !is_true(&session) {
        return Ok(false);
    }
    let line = "clarify resolver unavailable; falling back to text dispatch";
    let Some(questions) = module(bot, "approval.clarify_gateway", line).await? else {
        return Ok(false);
    };
    if choice == "other" {
        // The next message of the person is the answer. Without this it would stop the work that waits for it.
        let waits = match except(questions.call::<Value>("mark_awaiting_text", [&id]).await)? {
            Ok(waits) => is_true(&waits),
            Err(error) => {
                let line = format!("[whatsapp_cloud] mark_awaiting_text failed for {id}");
                log_error(bot, MODULE, "error", &line, &error).await?;
                false
            }
        };
        if !waits {
            tracing::info!(
                "[whatsapp_cloud] clarify 'Other' tap but entry missing (clarify_id={id}); falling back to text"
            );
            return Ok(false);
        }
        state.call::<()>("__setitem__", (&id, session)).await?;
        let words = say(bot, "clarify_type_answer").await?;
        reply(bot, &to, words, "clarify other-prompt").await?;
        return Ok(true);
    }
    let Some(number) = integer(&choice) else {
        tracing::warn!(
            "[whatsapp_cloud] clarify tap had non-int choice: {}",
            quoted(&choice)
        );
        state.call::<()>("__setitem__", (&id, session)).await?;
        return Ok(false);
    };
    let title = inner.get("title").filter(|title| is_true(title));
    let title = title.map_or_else(|| (number + 1).to_string(), str_of);
    if !questions
        .call::<Truth>("resolve_gateway_clarify", (&id, title))
        .await?
        .0
    {
        tracing::info!(
            "[whatsapp_cloud] clarify resolver reported no waiter (clarify_id={id}) — falling back to text"
        );
        return Ok(false);
    }
    Ok(true)
}

async fn allow(bot: &Live<'_>, to: Value, parts: Vec<String>) -> Step<bool> {
    let [_, id, choice] = three(parts)?;
    let state = bot.part("_exec_approval_state").await?;
    let session: Value = state.call("get", [&id]).await?;
    let requests = bot.part_of("_approval_request_ids", ()).await?;
    let request: Value = requests.call("get", [&id]).await?;
    let extra = bot.child("config.extra").await?;
    let named = json!({"extra": extra, "request_id": request, "choice": choice});
    let ask = bot.other("gateway.approval_actor:approval_refusal");
    let requester = ask
        .call_named("", (text_of(Some(&session)), &to), named)
        .await?;
    if is_refused(bot, &to, requester).await? {
        return Ok(true);
    }
    let line = "[whatsapp_cloud] approval tap with no matching state (approval_id=%s) — likely stale; falling back to text";
    let choices = json!({"$tuple": ["approve", "deny"]});
    let session: Value = bot
        .call("_pop_tap_state", (&state, &id, line, &choice, choices))
        .await?;
    if !is_true(&session) {
        return Ok(false);
    }
    let request: Value = requests.call("pop", (&id, ())).await?;
    let Some(gate) = module(bot, "approval.gate", "approval resolver unavailable").await? else {
        return Ok(false);
    };
    let named = json!({"actor_id": to, "extra": extra});
    let args = (&session, &choice, request);
    let count: Value = gate
        .call_named("resolve_gateway_approval_card", args, named)
        .await?;
    let words = if is_true(&count) {
        if choice == "approve" {
            "approved"
        } else {
            "denied"
        }
    } else {
        // The time was over, and then the command was refused already.
        tracing::info!(
            "[whatsapp_cloud] approval resolver reported no waiter (session_key={}) — likely already resolved",
            str_of(&session)
        );
        "approval_expired"
    };
    reply(bot, &to, say(bot, words).await?, "approval confirm").await?;
    Ok(true)
}

async fn confirm(bot: &Live<'_>, to: Value, parts: Vec<String>) -> Step<bool> {
    let [_, choice, id] = three(parts)?;
    let state = bot.part("_slash_confirm_state").await?;
    let session: Value = state.call("get", [&id]).await?;
    let named = json!({"extra": bot.child("config.extra").await?});
    let ask = bot.other("gateway.approval_actor:slash_confirm_refusal");
    let requester = ask
        .call_named("", (text_of(Some(&session)), &id, &to), named)
        .await?;
    if is_refused(bot, &to, requester).await? {
        return Ok(true);
    }
    let line =
        "[whatsapp_cloud] slash_confirm tap with no matching state (confirm_id=%s) — likely stale";
    let choices = json!({"$tuple": ["once", "always", "cancel"]});
    let session: Value = bot
        .call("_pop_tap_state", (&state, &id, line, &choice, choices))
        .await?;
    if !is_true(&session) {
        return Ok(false);
    }
    let line = "slash_confirm resolver unavailable";
    let Some(commands) = module(bot, "approval.slash_confirm", line).await? else {
        return Ok(false);
    };
    match except(
        commands
            .call::<Value>("resolve", (session, &id, &choice))
            .await,
    )? {
        Ok(words) if is_true(&words) => reply(bot, &to, words, "slash_confirm reply").await?,
        Ok(_) => {}
        Err(error) => {
            let line = "[whatsapp_cloud] slash_confirm.resolve failed";
            log_error(bot, MODULE, "error", line, &error).await?;
        }
    }
    Ok(true)
}
