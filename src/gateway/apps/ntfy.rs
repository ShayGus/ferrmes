//! The chat app ntfy, which sends short notes to a phone. The stream of new messages and the key stay in Python, and
//! Rust decides what the bot does with the messages.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::gateway::{
    apps::{
        text::{length, text_of},
        things::{failed, result},
    },
    commands::{
        function,
        step::{Step, except, is_a},
    },
    python::{first_letters, is_true, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Bytes, members},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.ntfy.adapter:_truncate_body",
        &[],
        |call| {
            let (text, place): (String, String) = (call.get("message")?, call.get("context")?);
            let size = length(&text);
            if size > MOST {
                tracing::warn!(
                    "{place}: truncating message from {size} to {MOST} chars (ntfy limit)"
                );
            }
            Answer::of(&start_of(&text, MOST))
        },
    ),
    function!(
        "plugins.platforms.ntfy.adapter:_response_message_id",
        |call| { id_in(&Live::argument(&call, "resp")).await }
    ),
    function!("plugins.platforms.ntfy.adapter:_server_url", |call| {
        let extra = Live::argument(&call, "extra");
        async {
            let args = (&extra, "server", "NTFY_SERVER_URL", SERVER);
            let address: String = extra
                .function(&format!("{HERE}_extra_or_secret"), args)
                .await?;
            Step::Ok(address.trim_end_matches('/').to_owned())
        }
        .await
    }),
    function!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter._fatal_status",
        |call| {
            let status: u16 = call.get("status_code")?;
            stop_after(&Live::argument(&call, "self"), status).await
        }
    ),
    function!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter._on_message",
        |call| {
            let event: Map<String, Value> = call.get("event")?;
            receive(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!("plugins.platforms.ntfy.adapter:NtfyAdapter.send", |call| {
        let (chat, text): (String, String) = (call.get("chat_id")?, call.get("content")?);
        let metadata: Option<Map<String, Value>> = call.get("metadata")?;
        send(
            &Live::argument(&call, "self"),
            chat,
            &text,
            &metadata.unwrap_or_default(),
        )
        .await
    }),
    Rule::plain(
        "plugins.platforms.ntfy.adapter:NtfyAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Value = call.get("chat_id")?;
            Some(json!({"name": chat, "type": "dm"}).into())
        },
    ),
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.ntfy.adapter:";
const SERVER: &str = "https://ntfy.sh";
/// The most letters in one message.
const MOST: usize = 4096;
/// The bot puts this word on its messages, and it does not read a message with it.
const OWN: &str = "hermes-agent";

fn start_of(text: &str, most: usize) -> Bytes {
    Bytes(first_letters(text, most).as_bytes().to_vec())
}

async fn name_of(me: &Live<'_>) -> Step<String> {
    me.field("name").await
}

/// The id of a new message. An answer without one gets a random id.
async fn id_in(answer: &Live<'_>) -> Step<Value> {
    let body = except(answer.call::<Value>("json", ()).await)?;
    let id = body.ok().and_then(|body| body.get("id").cloned());
    Ok(id.filter(is_true).unwrap_or_else(|| {
        let id = Uuid::new_v4().simple().to_string();
        first_letters(&id, 12).into()
    }))
}

/// A wrong key or a topic that is not there. A new try does not help.
async fn stop_after(me: &Live<'_>, status: u16) -> Step<()> {
    let (code, text, reason) = match status {
        401 => {
            tracing::error!(
                "[{}] Authentication failed (401) — stopping reconnect loop. Check NTFY_TOKEN.",
                name_of(me).await?
            );
            (
                "ntfy_unauthorized",
                "ntfy server rejected auth (401). Check NTFY_TOKEN.".to_owned(),
                "401 Unauthorized",
            )
        }
        404 => {
            let topic: String = me.field("_topic").await?;
            tracing::error!(
                "[{}] Topic not found (404): {topic} — stopping reconnect loop.",
                name_of(me).await?
            );
            (
                "ntfy_topic_not_found",
                format!("ntfy topic '{topic}' returned 404. Check NTFY_TOPIC."),
                "404 Not Found",
            )
        }
        _ => return Ok(()),
    };
    me.call_named::<IgnoredAny>(
        "_set_fatal_error",
        (code, text),
        json!({"retryable": false}),
    )
    .await?;
    Err(HermesError::new(
        &format!("{HERE}_FatalStreamError"),
        reason,
    ))
}

/// Takes a message. The app has no persons, and the title comes from the sender. So the topic is the person.
async fn receive(me: &Live<'_>, event: &Map<String, Value>) -> Step<()> {
    let known = |name: &str| event.get(name).filter(|value| is_true(value)).cloned();
    let id = known("id").unwrap_or_else(|| Uuid::new_v4().simple().to_string().into());
    if me.call("_dedup.is_duplicate", [&id]).await? {
        tracing::debug!(
            "[{}] Duplicate message {}, skipping",
            name_of(me).await?,
            text_of(Some(&id))
        );
        return Ok(());
    }
    let words = event.get("tags").and_then(members);
    if words.is_some_and(|words| words.iter().any(|word| word == OWN)) {
        tracing::debug!("[{}] Skipping own message (echo tag)", name_of(me).await?);
        return Ok(());
    }
    let text = text_of(event.get("message"));
    let text = strip(&text);
    if text.is_empty() {
        tracing::debug!("[{}] Empty message body, skipping", name_of(me).await?);
        return Ok(());
    }
    let topic = match known("topic") {
        Some(topic) => topic,
        None => me.field("_topic").await?,
    };
    let named = json!({
        "chat_id": topic, "chat_name": topic, "chat_type": "dm", "user_id": topic, "user_name": topic,
        "message_id": id,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let clock = me.other(&format!("{HERE}datetime"));
    let zone = json!({"tz": me.other(&format!("{HERE}UTC"))});
    let mut time = clock.part_of_named("now", (), zone.clone()).await?;
    if let Some(sent) = known("time") {
        let read = async {
            let sent: Value = me.function("builtins:int", [sent]).await?;
            clock.part_of_named("fromtimestamp", [sent], zone).await
        };
        match read.await {
            Ok(sent) => time = sent,
            Err(error) if is_a(me, &error, &WRONG_TIME).await? => {}
            Err(error) => return Err(error),
        }
    }
    let named = json!({
        "text": text, "message_type": me.other(&format!("{HERE}MessageType.TEXT")), "source": source,
        "message_id": id, "raw_message": me.given("event"), "timestamp": time,
    });
    let message = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    tracing::debug!(
        "[{}] Message on topic {}: {}",
        name_of(me).await?,
        text_of(Some(&topic)),
        first_letters(text, 80)
    );
    me.call::<IgnoredAny>("handle_message", [message])
        .await
        .map(|_| ())
}

/// What `datetime.fromtimestamp` raises for a time that is no time.
const WRONG_TIME: [&str; 3] = [
    "builtins:ValueError",
    "builtins:OSError",
    "builtins:TypeError",
];

async fn send(
    me: &Live<'_>,
    chat: String,
    text: &str,
    metadata: &Map<String, Value>,
) -> Step<Value> {
    let mut topic = text_of(metadata.get("publish_topic"));
    if topic.is_empty() {
        topic = text_of(Some(&me.field("_publish_topic").await?));
    }
    if topic.is_empty() {
        topic = chat;
    }
    if !me
        .function::<bool>("builtins:bool", [me.given("self._http_client")])
        .await?
    {
        return Ok(failed("HTTP client not initialized"));
    }
    let extra: Option<Map<String, Value>> = me.field("config.extra").await?;
    let is_markdown = extra
        .as_ref()
        .and_then(|extra| extra.get("markdown"))
        .is_some_and(is_true);
    // The key goes from Python to Python.
    let head = me
        .other(&format!("{HERE}_publish_headers"))
        .part_of("", (me.given("self._token"), is_markdown))
        .await?;
    let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
    let size = length(text);
    if size > most {
        tracing::warn!(
            "[{}] Message truncated from {size} to {most} chars (ntfy limit)",
            name_of(me).await?
        );
    }
    let named = json!({"content": start_of(text, most), "headers": head, "timeout": 15.0});
    let server: String = me.field("_server").await?;
    let work = async {
        let args = [format!("{server}/{topic}")];
        let answer = me.part_of_named("_http_client.post", args, named).await?;
        let status: u16 = answer.field("status_code").await?;
        if status < 300 {
            let id: Value = me
                .function(&format!("{HERE}_response_message_id"), [answer])
                .await?;
            return Ok(result(json!({"success": true, "message_id": id})));
        }
        let text: String = answer.field("text").await?;
        let text = first_letters(&text, 200);
        tracing::warn!("[{}] Send failed HTTP {status}: {text}", name_of(me).await?);
        Ok(failed(&format!("HTTP {status}: {text}")))
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) if is_a(me, &error, &[&format!("{HERE}httpx.TimeoutException")]).await? => {
            Ok(failed("Timeout publishing to ntfy"))
        }
        Err(error) => {
            tracing::error!("[{}] Send error: {}", name_of(me).await?, error.text());
            Ok(failed(&error.text()))
        }
    }
}
