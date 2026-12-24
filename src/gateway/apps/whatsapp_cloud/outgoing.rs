//! What the bot sends to a person, and how it reads the answers of Meta.

use serde_json::{Map, Value, json};

use super::MODULE;
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::{Step, except, log_error},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Truth, Tuple, is_true},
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
    app!("_response_error", |bot| async {
        problem(&bot.given("resp")).await
    }),
    app!(
        "_post_messages",
        |bot, payload: Value, fail_log: String, reject_log: String, reject_args: Items<Value>| async {
            let (messages, problem) =
                post(bot, payload, &fail_log, &reject_log, reject_args.0).await?;
            Ok(Tuple {
                items: (messages, problem),
            })
        }
    ),
    app!(
        "_post_message_result",
        |bot, payload: Value, log_kwargs: Map<String, Value>| async {
            if bot.child("_http_client").await?.is_none() {
                return Ok(failed("Not connected"));
            }
            let answer = bot
                .call_named("_post_messages", [payload], log_kwargs.into())
                .await?;
            let Tuple {
                items: (messages, problem),
            }: Tuple<(Vec<Value>, Value)> = answer;
            if !problem.is_null() {
                return Ok(failed(problem));
            }
            let id = messages.first().map(|message| message["id"].clone());
            Ok(sent(&json!({"success": true, "message_id": id})))
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._outbound_payload",
        &[],
        |call, chat_id: Value, kind: String, block: Value, reply_to: Value| {
            payload(&chat_id, &kind, &block, &reply_to)
        }
    ),
    app!("send", |bot,
                  chat_id: Value,
                  content: Option<String>,
                  reply_to: Value| {
        send(bot, chat_id, content, reply_to)
    }),
    app!("send_typing", |bot, chat_id: Value| type_there(
        bot, chat_id
    )),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.get_chat_info",
        &[],
        |call, chat_id: Value| json!({"name": chat_id, "type": "dm"})
    ),
];

/// The content of a message. It quotes the message `answered` if there is one.
pub(super) fn payload(chat: &Value, kind: &str, block: &Value, answered: &Value) -> Value {
    let mut payload = json!({
        "messaging_product": "whatsapp", "recipient_type": "individual", "to": chat, "type": kind,
    });
    payload[kind] = block.clone();
    if is_true(answered) {
        payload["context"] = json!({"message_id": answered});
    }
    payload
}

/// The error in an answer of Meta that is not good.
pub(super) async fn problem(answer: &Live<'_>) -> Step<String> {
    let status = str_of(&answer.field("status_code").await?);
    let body = if let Ok(body) = except(answer.call::<Value>("json", ()).await)? {
        body
    } else {
        let text: String = answer.field("text").await?;
        json!({"raw": text.chars().take(500).collect::<String>()})
    };
    let error = body.get("error").filter(|error| is_true(error));
    let words = [
        error.and_then(|error| error.get("message")),
        body.get("raw"),
    ];
    let words = words.into_iter().flatten().find(|words| is_true(words));
    let words = words.map_or_else(|| "unknown error".to_owned(), str_of);
    let code = error
        .and_then(|error| error.get("code"))
        .filter(|code| !code.is_null());
    Ok(match code {
        Some(code) => format!("graph error {} (HTTP {status}): {words}", str_of(code)),
        None => format!("HTTP {status}: {words}"),
    })
}

async fn ask<'a>(bot: &Live<'a>, content: &Value) -> Step<Live<'a>> {
    let place: String = bot.call("_graph_url", ["messages"]).await?;
    let headers: Value = bot.call("_auth_headers", ()).await?;
    let named = json!({"headers": headers, "json": content});
    bot.part("_http_client")
        .await?
        .part_of_named("post", [place], named)
        .await
}

/// Sends the content to Meta. The answer has the messages that this made, or the error.
async fn post(
    bot: &Live<'_>,
    content: Value,
    when_broken: &str,
    when_refused: &str,
    more: Vec<Value>,
) -> Step<(Vec<Value>, Option<String>)> {
    let answer = match except(ask(bot, &content).await)? {
        Ok(answer) => answer,
        Err(error) => {
            log_error(bot, MODULE, "error", when_broken, &error).await?;
            return Ok((Vec::new(), Some(words_of(&error))));
        }
    };
    let status: Value = answer.field("status_code").await?;
    if status != 200 {
        let problem: String = bot.call("_response_error", [&answer]).await?;
        let mut words = vec![json!(when_refused), status];
        words.extend(more);
        words.push(json!(problem));
        let log = bot.other("plugins.platforms.whatsapp_cloud.adapter:logger");
        log.call::<()>("warning", words).await?;
        return Ok((Vec::new(), Some(problem)));
    }
    let answer = except(answer.call::<Value>("json", ()).await)?.unwrap_or_default();
    let messages = answer.get("messages").and_then(Value::as_array);
    Ok((messages.cloned().unwrap_or_default(), None))
}

/// `str(error) or type(error).__name__`.
fn words_of(error: &HermesError) -> String {
    let words = error.text();
    if !words.is_empty() {
        return words;
    }
    let name = error.class_name();
    name.rsplit(['.', ':']).next().unwrap_or(name).to_owned()
}

async fn send(bot: &Live<'_>, chat: Value, text: Option<String>, answered: Value) -> Step<Value> {
    if bot.child("_http_client").await?.is_none() {
        return Ok(failed("Not connected"));
    }
    let Some(text) = text.filter(|text| !strip(text).is_empty()) else {
        return Ok(sent(&json!({"success": true, "message_id": null})));
    };
    let text: String = bot.call("format_message", [text]).await?;
    let most: Value = bot.call("_outgoing_chunk_limit", ()).await?;
    let chunks: Vec<String> = bot.call("truncate_message", (&text, most)).await?;
    let mut last = Value::Null;
    for (index, chunk) in chunks.iter().enumerate() {
        // Only the first part quotes the message of the person.
        let answered = if index == 0 { &answered } else { &Value::Null };
        let block = json!({"body": chunk, "preview_url": true});
        let named = json!({
            "fail_log": "[whatsapp_cloud] send failed",
            "reject_log": "[whatsapp_cloud] send rejected (status=%d): %s",
        });
        let content = payload(&chat, "text", &block, answered);
        let answer = bot.call_named("_post_messages", [content], named).await?;
        let Tuple {
            items: (messages, problem),
        }: Tuple<(Vec<Value>, Value)> = answer;
        if !problem.is_null() {
            return Ok(failed(problem));
        }
        if let Some(message) = messages.first() {
            last = message["id"].clone();
        }
    }
    if is_true(&last) {
        // An answer to this message has only its number, so the gateway keeps the text.
        remember(bot, &chat, &last, &text).await?;
    }
    Ok(sent(&json!({"success": true, "message_id": last})))
}

/// Keeps the text of a message, so that the gateway knows what a later message quotes.
pub(super) async fn remember(bot: &Live<'_>, chat: &Value, id: &Value, text: &str) -> Step<()> {
    let keep = "plugins.platforms.whatsapp_cloud.adapter:rich_sent_store.record_async";
    bot.function::<Value>(keep, (chat, id, text))
        .await
        .map(drop)
}

/// Shows the last message of the person as read, and that the bot is typing. Nothing here may stop an answer.
async fn type_there(bot: &Live<'_>, chat: Value) -> Step<()> {
    /// Meta says so for a message that is more than 30 days old.
    const TOO_OLD: i64 = 131_009;
    let id: Value = bot.call("_last_inbound_wamid_by_chat.get", [chat]).await?;
    if !is_true(&id) || bot.child("_http_client").await?.is_none() {
        return Ok(());
    }
    let content = json!({
        "messaging_product": "whatsapp", "status": "read", "message_id": id, "typing_indicator": {"type": "text"},
    });
    let Ok(answer) = except(ask(bot, &content).await)? else {
        return Ok(());
    };
    let status: Value = answer.field("status_code").await?;
    if status == 200 {
        return Ok(());
    }
    let body = except(answer.call::<Value>("json", ()).await)?.unwrap_or_default();
    let code = body.pointer("/error/code").cloned().unwrap_or_default();
    if code == TOO_OLD {
        tracing::info!(
            "[whatsapp_cloud] typing/read indicator rejected: wamid {} likely older than 30 days",
            text_of(Some(&id))
        );
    } else {
        let (status, code) = (str_of(&status), str_of(&code));
        tracing::debug!("[whatsapp_cloud] typing/read indicator returned {status} ({code})");
    }
    Ok(())
}

/// Whether Hermes says that a message went out.
pub(super) async fn is_sent(result: &Live<'_>) -> Step<bool> {
    Ok(result.field::<Truth>("success").await?.0)
}
