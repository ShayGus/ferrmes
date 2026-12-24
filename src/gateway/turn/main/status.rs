//! The texts that a person sees while the agent works: steps, warnings and questions for a permission.

use serde_json::{Value, json};

use super::errors::{is_provider_error, is_raw, platform, without_secrets};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::{Dictionary, field, is_dictionary},
    },
    busy::made,
    delivery::objects::translated,
    pattern::Pattern,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Truth, is_true, is_word, members},
    },
};

const OF_PLATFORM: &str = ".platform.value";
const LOAD: &str = "gateway.run:_load_gateway_config";
const NOISE: &str = "gateway.run:_TELEGRAM_NOISY_STATUS_RE.search";
const PROGRESS: &str = "gateway.run:_COMPRESSION_PROGRESS_STATUS_RE.search";
const TIMEOUT: &str = "concurrent.futures:TimeoutError";

static COMMAND: Pattern = Pattern::new(r"(?<![\w:/])/([A-Za-z0-9][A-Za-z0-9_-]*)", "");

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_gateway_compression_progress_notices_enabled",
        |call| async { shows_progress(&Live::name(call, LOAD)).await }
    ),
    plain!(
        "gateway.run:_non_conversational_metadata",
        &[OF_PLATFORM],
        |call, metadata: Value| {
            if platform(call)? == "discord" {
                with_mark(&metadata, "non_conversational")
            } else {
                metadata
            }
        }
    ),
    plain!(
        "gateway.run:_interim_metadata",
        &[],
        |_call, metadata: Value| with_mark(&metadata, "_interim_send")
    ),
    flow!(
        "gateway.run:_prepare_gateway_status_message",
        &[OF_PLATFORM],
        |call, message: Value, chat_type: Value| async {
            let text = Some(&message).filter(|message| is_true(message));
            let text = strip(&text.map_or_default(str_of)).to_owned();
            if text.is_empty() {
                return Ok(None);
            }
            if platform(call).is_some_and(|platform| is_raw(&platform)) {
                return Ok(Some(text));
            }
            let near = Live::argument(call, "message");
            for_person(&near, text, &message, chat_type).await
        }
    ),
    plain!(
        "gateway.run:render_notice_line",
        &[".notice.text"],
        |call| {
            let text: Option<Value> = call.maybe(".notice.text").ok()?;
            let text = text.filter(is_true).map_or_default(|text| str_of(&text));
            strip(&text).to_owned()
        }
    ),
    flow!(
        "gateway.run:_send_or_update_status_coro",
        |call, chat_id: Value, status_key: Value, content: Value, metadata: Value| async {
            let adapter = Live::argument(call, "adapter");
            let named = json!({"metadata": metadata});
            // An app that can change a message shows one line for each kind of status.
            match adapter.method("send_or_update_status").await? {
                Some(send) => {
                    let args = (chat_id, status_key, content);
                    send.make_named("", args, named).await
                }
                None => adapter.make_named("send", (chat_id, content), named).await,
            }
        }
    )
    .keeps(&["adapter"]),
    flow!(
        "gateway.run:_format_exec_approval_fallback",
        |call,
         command: Value,
         description: Value,
         command_prefix: Value,
         allow_permanent: Truth,
         allow_session: Truth,
         smart_denied: Truth| async {
            let near = Live::argument(call, "command");
            let is_warned = smart_denied.0;
            let is_wide = !is_warned && allow_session.0;
            let choices = [
                ("once", true),
                ("session", is_wide),
                ("always", is_wide && allow_permanent.0),
                ("deny", true),
            ];
            let choices = choices.into_iter().filter(|(_, is_there)| *is_there);
            let choices: Vec<_> = choices.map(|(choice, _)| choice).collect();
            let question = Question {
                near: &near,
                prefix: &command_prefix,
            };
            question
                .text(command, description, is_warned, &choices)
                .await
        }
    ),
    flow!(
        "gateway.run:_approval_send_outcome",
        |call, timeout: Value| async {
            if let Some(future) = Live::optional(call, "future") {
                return outcome(&future, &timeout).await;
            }
            tracing::warn!("Prompt send failed: no scheduling future (loop unavailable)");
            Ok("failed")
        }
    )
    .keeps(&["future"]),
    plain!(
        "gateway.run:_resolve_progress_thread_id",
        &[OF_PLATFORM],
        |call, source_thread_id: Value, event_message_id: Value, reply_in_thread: Truth| {
            let [thread, message] = [&source_thread_id, &event_message_id]
                .map(|id| Some(id).filter(|id| is_true(id)).map(str_of));
            if !reply_in_thread.0 {
                // This thread is only the name of the message, so the answer goes to the chat itself.
                thread.filter(|thread| message.as_ref() != Some(thread))
            } else if thread.is_some() {
                thread
            } else {
                let platform = platform(call)?;
                let has_threads = ["slack", "mattermost", "buzz"].contains(&platform.as_str());
                message.filter(|_| has_threads)
            }
        }
    ),
    plain!(
        "gateway.run:_has_platform_display_override",
        &[],
        |_call, user_config: Value, platform_key: String, setting: String| {
            is_set_for(&user_config, &platform_key, &setting)
        }
    ),
    flow!(
        "gateway.run:_resolve_gateway_display_bool",
        &[OF_PLATFORM],
        |call,
         user_config: Value,
         platform_key: String,
         setting: String,
         default: Value,
         require_platform_override_for: Value| async {
            let given = platform(call).filter(|platform| !platform.is_empty());
            let place = given.unwrap_or_else(|| strip(&platform_key).to_lowercase());
            let strict = members(&require_platform_override_for)
                .into_iter()
                .flatten();
            let is_strict = strict.map(name_of).any(|name| name == place);
            if is_strict && !is_set_for(&user_config, &platform_key, &setting) {
                return Ok(false);
            }
            let read = Live::name(call, "gateway.display_config:resolve_display_setting");
            let config = Object::argument("user_config");
            let value: Value = read
                .call("", (config, platform_key, setting, &default))
                .await?;
            Ok(match value {
                Value::Null => is_true(&default),
                Value::String(text) => is_yes(&text),
                value => is_true(&value),
            })
        }
    ),
    flow!(
        "gateway.run:_telegramize_command_mentions",
        &[OF_PLATFORM],
        |call, text: Value, platform: Value| async {
            let value: Option<Value> = call.maybe(OF_PLATFORM).ok().flatten();
            let is_telegram = is_word(value.as_ref().unwrap_or(&platform), "telegram");
            match text.as_str().filter(|_| is_telegram) {
                Some(text) => {
                    let near = Live::argument(call, "text");
                    for_telegram(&near, text).await.map(Value::from)
                }
                None => Ok(text),
            }
        }
    ),
];

/// `str(getattr(platform, "value", platform) or "").strip().lower()` for a platform in a list.
fn name_of(platform: &Value) -> String {
    let value = platform.get("v").unwrap_or(platform);
    let value = Some(value).filter(|value| is_true(value));
    strip(&value.map_or_default(str_of)).to_lowercase()
}

fn is_yes(text: &str) -> bool {
    ["true", "yes", "1", "on"].contains(&strip(text).to_lowercase().as_str())
}

/// The same values with one more, which says what kind of message it is.
fn with_mark(metadata: &Value, mark: &str) -> Value {
    let mut metadata = Dictionary::or_empty(Some(metadata));
    metadata.set(mark.into(), true.into());
    json!(metadata)
}

fn is_set_for(config: &Value, platform: &str, setting: &str) -> bool {
    let mut part = Some(config);
    for name in ["display", "platforms", platform] {
        part = part
            .filter(|part| is_dictionary(part))
            .and_then(|part| field(part, name));
    }
    part.is_some_and(|part| is_dictionary(part) && field(part, setting).is_some())
}

/// Whether the person wants to see that a long conversation becomes shorter.
async fn shows_progress(load: &Live<'_>) -> Done<bool> {
    let config = except(load.call::<Value>("", ()).await)?.unwrap_or_default();
    let shows = field(&config, "compression").and_then(|part| field(part, "progress_notices"));
    Ok(shows.is_some_and(|shows| is_yes(&str_of(shows))))
}

/// A status for a person in an app. `None` means that it only belongs into the log.
async fn for_person(
    near: &Live<'_>,
    text: String,
    message: &Value,
    chat: Value,
) -> Done<Option<String>> {
    let is_private = "gateway.run:hidden_outside_dm";
    let is_last = "gateway.run:is_terminal_failure_status";
    let given = Object::argument("message");
    if near
        .function::<bool>(is_private, (chat, str_of(message)))
        .await?
        || near.function::<bool>(is_last, [given]).await?
    {
        return Ok(None);
    }
    let text = without_secrets(near, &text).await?;
    if near.made_by(NOISE, [&text]).await?.is_some() {
        let wants = "gateway.run:_gateway_compression_progress_notices_enabled";
        let is_wanted = near.function::<bool>(wants, ()).await?
            && near.made_by(PROGRESS, [&text]).await?.is_some();
        if !is_wanted {
            return Ok(None);
        }
    }
    Ok(Some(text).filter(|text| !is_provider_error(text)))
}

/// The question for a permission, for an app without buttons.
struct Question<'a> {
    near: &'a Live<'a>,
    prefix: &'a Value,
}

impl Question<'_> {
    async fn say(&self, name: &str, values: Value) -> Done<String> {
        translated(self.near, &format!("gateway.exec_approval.{name}"), values).await
    }

    /// The command stays whole, because a person can only allow what they read.
    async fn text(
        &self,
        command: Value,
        reason: Value,
        is_warned: bool,
        choices: &[&str],
    ) -> Done<String> {
        let base = |name: &str| {
            self.near
                .other(&format!("gateway.platforms.base_exec_approval:{name}"))
        };
        let heading = if is_warned {
            self.say("smart_deny_heading", json!({})).await?
        } else {
            let title: String = base("ea_header_text").call("", ()).await?;
            format!("⚠️ **{title}**")
        };
        let mut texts = Vec::new();
        for choice in choices {
            let named = json!({"prefix": self.prefix});
            texts.push(self.say(&format!("text_choice_{choice}"), named).await?);
        }
        let label: Value = base("ea_reason_label_text").call("", ()).await?;
        let body = json!({"heading": heading, "command": command, "reason_label": label, "reason": reason});
        let body = self.say("text_body", body).await?;
        let joiner = self.say("text_choice_joiner", json!({})).await?;
        let last = texts.pop();
        let last = self
            .say("text_choice_last", json!({"choice": last}))
            .await?;
        let seconds = made(
            "gateway.platforms.base_exec_approval:approval_timeout_seconds",
            &json!([]),
        );
        let limit: String = base("format_approval_deadline_line")
            .call("", [seconds])
            .await?;
        Ok(format!("{body}{}{last}{limit}", texts.join(&joiner)))
    }
}

/// What became of a question for a permission. `ambiguous` means that the person can still have it, so it does not go
/// out again. `declined` means that this chat must not get it in any form.
async fn outcome(future: &Live<'_>, timeout: &Value) -> Done<&'static str> {
    let wait = future.make_named("result", (), json!({"timeout": timeout}));
    let result = match except(wait.await)? {
        Ok(result) => result,
        Err(error) if is_a(future, &error, &[TIMEOUT]).await? => return Ok("ambiguous"),
        Err(error) => {
            tracing::warn!("Prompt send failed: {}", error.text());
            return Ok("failed");
        }
    };
    let mut reason = Value::Null;
    if let Some(result) = result {
        if result.is_on("success").await? {
            return Ok("sent");
        }
        reason = result.known_field("error").await?.unwrap_or_default();
        let raw: Option<Value> = result.known_field("raw_response").await?;
        let raw = raw.filter(is_dictionary).unwrap_or_default();
        if field(&raw, "ambiguous").is_some_and(is_true) {
            let error = str_of(field(&raw, "error").unwrap_or(&Value::Null));
            tracing::warn!("Prompt send AMBIGUOUS (lost ack): {error}");
            return Ok("ambiguous");
        }
        let declined = "gateway.relay.egress:declined_send";
        if result.function::<bool>(declined, [&result]).await? {
            let reason = str_of(&reason);
            tracing::warn!("Prompt send DECLINED by connector egress guard: {reason}");
            return Ok("declined");
        }
    }
    let reason = Some(reason).filter(is_true);
    let reason = reason.map_or_else(|| "unknown error".to_owned(), |reason| str_of(&reason));
    tracing::warn!("Prompt send failed: {reason}");
    Ok("failed")
}

/// Telegram takes only small letters, numbers and `_` in the name of a command.
async fn for_telegram(near: &Live<'_>, text: &str) -> Done<String> {
    let names: Vec<_> = COMMAND
        .all(text)
        .filter_map(|found| found.get(1).map(|name| name.as_str()))
        .collect();
    if names.is_empty() {
        return Ok(text.to_owned());
    }
    let clean = Object::name("hermes_cli.commands_platforms:_sanitize_telegram_name");
    let names = made("builtins:map", &(clean, names));
    let names: Vec<Value> = near.function("builtins:list", [names]).await?;
    let mut names = names.iter();
    Ok(COMMAND.replace(text, |found| {
        let name = names.next().filter(|name| is_true(name));
        match name {
            Some(name) => format!("/{}", str_of(name)),
            None => found.get(0).map_or_default(|all| all.as_str().to_owned()),
        }
    }))
}
