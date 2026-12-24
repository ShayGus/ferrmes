//! The small signs in iMessage: a reaction to a message, and "is typing". The bot also remembers here which messages
//! came last.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    content::{is_only_pictures_of_link, key_of, known_link},
};
use crate::gateway::{
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::{is_true, strip},
    rules::{Rule, live::Live},
};

macro_rules! bot {
    ($name:literal, |$call:ident, $me:ident| $work:expr) => {
        function!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |$call| {
                let $me = Live::argument(&$call, "self");
                $work
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    bot!("_sidecar_try", |call, me| {
        let what: String = call.get("what")?;
        attempt(&me, me.given("path"), me.given("body"), &what).await
    }),
    bot!("send_typing", |call, me| {
        let chat: Value = call.get("chat_id")?;
        async {
            let now = now(&me).await?;
            let last: Float = me.call("_typing_last_sent.get", (&chat, 0.0)).await?;
            if now - last.0 < TYPING_SECONDS {
                return Ok(());
            }
            me.put("_typing_last_sent", &chat, now).await?;
            type_on(&me, &chat, "start", "send_typing").await
        }
        .await
    }),
    bot!("stop_typing", |call, me| {
        let chat: Value = call.get("chat_id")?;
        async {
            me.call::<Value>("_typing_last_sent.pop", (&chat, Value::Null))
                .await?;
            type_on(&me, &chat, "stop", "stop_typing").await
        }
        .await
    }),
    bot!("_record_sent_message", |call, me| {
        let id: Value = call.get("message_id")?;
        remember_own(&me, &id).await
    }),
    bot!("_put_by_chat", |call, me| {
        let chat: String = call.get("chat_id")?;
        let most = me.given("self._LAST_INBOUND_CHATS_MAX");
        let args = (me.given("store"), key_of(&chat), me.given("value"), most);
        me.function::<()>(&format!("{HERE}bounded_put"), args).await
    }),
    bot!("_record_last_inbound", |call, me| {
        let (chat, id): (Option<String>, Value) = (call.get("chat_id")?, call.get("message_id")?);
        remember_last(&me, &chat.unwrap_or_default(), &id).await
    }),
    bot!("_record_recent_richlink", |call, me| {
        let (chat, text): (Option<String>, Option<String>) =
            (call.get("chat_id")?, call.get("text")?);
        remember_link(&me, &chat.unwrap_or_default(), &text.unwrap_or_default()).await
    }),
    bot!("_is_recent_richlink_preview", |call, me| {
        let (chat, content): (Option<String>, Value) = (call.get("chat_id")?, call.get("content")?);
        is_picture_of_new_link(&me, &chat.unwrap_or_default(), &content).await
    }),
    bot!("_reactions_enabled", |_call, me| {
        async {
            let read = format!("{HERE}_get_scoped_secret");
            let value: String = me.function(&read, ("PHOTON_REACTIONS", "false")).await?;
            let value = strip(&value).to_lowercase();
            Step::Ok(["true", "1", "yes", "on"].contains(&&*value))
        }
        .await
    }),
    bot!("_add_reaction", |_call, me| {
        let body = json!({
            "spaceId": me.given("chat_id"), "messageId": me.given("message_id"), "emoji": me.given("emoji"),
        });
        me.call::<bool>("_sidecar_try", ("/react", body, "add_reaction"))
            .await
    }),
    bot!("_remove_reaction", |_call, me| {
        let body = json!({"spaceId": me.given("chat_id"), "messageId": me.given("message_id")});
        me.call::<bool>("_sidecar_try", ("/unreact", body, "remove_reaction"))
            .await
    }),
    bot!("add_reaction", |call, me| {
        let (chat, id): (String, Value) = (call.get("chat_id")?, call.get("message_id")?);
        async {
            let Some(id) = target(&me, &chat, id).await? else {
                return Ok(refused(
                    "no message to react to — pass message_id (no inbound message seen in this chat since the \
                     gateway started)",
                ));
            };
            let args = (&chat, &id, me.given("emoji"));
            Step::Ok(if me.call::<bool>("_add_reaction", args).await? {
                json!({"success": true, "message_id": id})
            } else {
                refused("reaction failed (see gateway debug log)")
            })
        }
        .await
    }),
    bot!("remove_reaction", |call, me| {
        let (chat, id): (String, Value) = (call.get("chat_id")?, call.get("message_id")?);
        async {
            let Some(id) = target(&me, &chat, id).await? else {
                return Ok(refused("no message to unreact — pass message_id"));
            };
            Step::Ok(
                if me.call::<bool>("_remove_reaction", (&chat, &id)).await? {
                    json!({"success": true, "message_id": id})
                } else {
                    refused("unreact failed (see gateway debug log)")
                },
            )
        }
        .await
    }),
    bot!("on_processing_start", |_call, me| {
        async {
            if !me.call::<bool>("_reactions_enabled", ()).await? {
                return Ok(());
            }
            let event = me.given("event");
            let chat: Option<Value> = event.known_field("source.chat_id").await?;
            let id: Option<Value> = event.known_field("message_id").await?;
            if let (Some(chat), Some(id)) = (chat.filter(is_true), id.filter(is_true)) {
                me.call::<Value>("_add_reaction", (chat, id, "\u{1f440}"))
                    .await?;
            }
            Step::Ok(())
        }
        .await
    }),
];

/// The bot says at most so often that it is typing.
const TYPING_SECONDS: f64 = 5.0;
/// The picture of a link comes at most so long after the link.
const PICTURE_SECONDS: f64 = 30.0;

pub(super) async fn now(me: &Live<'_>) -> Step<f64> {
    let now: Float = me.function(&format!("{HERE}time.time"), ()).await?;
    Ok(now.0)
}

/// Calls the program of Photon for something small. A problem is only a line in the log.
async fn attempt(me: &Live<'_>, path: Live<'_>, body: Live<'_>, what: &str) -> Step<bool> {
    let done = me.call::<IgnoredAny>("_sidecar_call", (path, body)).await;
    if let Err(error) = except(done)? {
        tracing::debug!("[photon] {what} failed: {}", error.text());
        return Ok(false);
    }
    Ok(true)
}

async fn type_on(me: &Live<'_>, chat: &Value, state: &str, what: &str) -> Step<()> {
    let body = json!({"spaceId": chat, "state": state});
    me.call::<Value>("_sidecar_try", ("/typing", body, what))
        .await
        .map(|_| ())
}

/// Remembers a message of the bot, so that it knows a reaction to one of its own messages.
pub(super) async fn remember_own(me: &Live<'_>, id: &Value) -> Step<()> {
    if !is_true(id) {
        return Ok(());
    }
    let most = me.given("self._SENT_IDS_MAX");
    let args = (me.given("self._sent_message_ids"), id, now(me).await?, most);
    me.function(&format!("{HERE}bounded_put"), args).await
}

async fn put_by_chat(me: &Live<'_>, store: &str, chat: &str, value: Value) -> Step<()> {
    let args = (me.given(&format!("self.{store}")), chat, value);
    me.call("_put_by_chat", args).await
}

/// Remembers the last message of a chat. A reaction goes to it when the agent names no other one.
pub(super) async fn remember_last(me: &Live<'_>, chat: &str, id: &Value) -> Step<()> {
    if chat.is_empty() || !is_true(id) {
        return Ok(());
    }
    put_by_chat(me, "_last_inbound_by_chat", chat, id.clone()).await
}

/// Remembers when a link came, because its picture comes as a message of its own.
pub(super) async fn remember_link(me: &Live<'_>, chat: &str, text: &str) -> Step<()> {
    if chat.is_empty() || known_link(me, text).await?.is_none() {
        return Ok(());
    }
    let now = now(me).await?;
    put_by_chat(me, "_recent_richlinks_by_chat", chat, now.into()).await
}

/// Whether a message is only the picture of a link that came a moment before.
pub(super) async fn is_picture_of_new_link(
    me: &Live<'_>,
    chat: &str,
    content: &Value,
) -> Step<bool> {
    if chat.is_empty() || !is_only_pictures_of_link(content) {
        return Ok(false);
    }
    let key = key_of(chat);
    let last: Option<Float> = me.call("_recent_richlinks_by_chat.get", [key]).await?;
    let Some(Float(last)) = last else {
        return Ok(false);
    };
    if now(me).await? - last > PICTURE_SECONDS {
        me.call::<Value>("_recent_richlinks_by_chat.pop", (key, Value::Null))
            .await?;
        return Ok(false);
    }
    Ok(true)
}

/// The message for a reaction: the one that the agent names, or the last one of the chat.
async fn target(me: &Live<'_>, chat: &str, id: Value) -> Step<Option<Value>> {
    let id = if is_true(&id) {
        id
    } else {
        me.call("_last_inbound_by_chat.get", [key_of(chat)]).await?
    };
    Ok(Some(id).filter(is_true))
}

fn refused(problem: &str) -> Value {
    json!({"success": false, "error": problem})
}
