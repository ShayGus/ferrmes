//! Messages, changes of messages, the sign that the bot writes, and the topics that the connector makes.

use serde_json::{Map, Value, json};

use super::{
    FILE, bot,
    chats::{Able, answer_of, app_of, name_of, own, profile_in},
    drafts::{absorb, drop_oldest, has_line, note_refusal, order, order_to, text_data},
    slack::{formatted_for, hints, prepare, with_status},
};
use crate::gateway::{
    apps::kit::{failed, is_set, sent},
    commands::step::{Step, except, log_error},
    python::{is_true, str_of},
    relay::{egress::is_refused, small::with_scope},
    rules::{Rule, live::Live, values::Tuple},
};

type Known = Map<String, Value>;

const TOPICS: &str = "_auto_thread_by_chat";
const WAITERS: &str = "_auto_thread_waiters";

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("send", |bot,
                  chat_id: Value,
                  content: Value,
                  reply_to: Value,
                  metadata: Option<Known>| async {
        send(
            bot,
            &chat_id,
            &content,
            reply_to,
            metadata.unwrap_or_default(),
        )
        .await
    }),
    bot!(
        "send_for_platform",
        |bot,
         logical_platform: Value,
         chat_id: Value,
         content: Value,
         reply_to: Value,
         metadata: Option<Known>,
         replay: bool| async {
            let app = str_of(&name_of(&logical_platform));
            let message = Message {
                chat: &chat_id,
                text: &content,
                reply_to,
                known: metadata.unwrap_or_default(),
            };
            send_to(bot, &app, message, replay).await
        }
    ),
    bot!("auto_thread_info_for_chat", |bot, chat_id: Value| async {
        bot.call::<Value>(&format!("{TOPICS}.get"), [str_of(&chat_id)])
            .await
    }),
    bot!(
        "wait_for_auto_thread_info",
        |bot, chat_id: Value, timeout: Value| async {
            topic_of_answer(bot, &str_of(&chat_id), &timeout).await
        }
    ),
    bot!(
        "edit_message",
        |bot, chat_id: Value, message_id: Value, content: Value, metadata: Option<Known>| async {
            if !has_line(bot).await? {
                return Ok(failed("no transport"));
            }
            let chat = str_of(&chat_id);
            let known = text_data(bot, &chat, metadata).await?;
            let action = json!({
                "op": "edit", "chat_id": chat_id, "message_id": message_id, "content": content, "metadata": known,
            });
            let result = order(bot, &chat, &action).await?;
            let mut fields = answer_of(&result);
            if !is_set(&fields, "message_id") {
                fields.insert("message_id".to_owned(), message_id);
            }
            fields.insert("raw_response".to_owned(), result);
            Ok(sent(&Value::Object(fields)))
        }
    ),
    bot!(
        "delete_message",
        |bot, chat_id: Value, message_id: Value| async {
            let chat = str_of(&chat_id);
            if !has_line(bot).await? || !Able::of_chat(bot, &chat, None).await?.lists("delete") {
                return Ok(false);
            }
            let work = async {
                let known = with_scope(bot, &chat, Map::new(), None).await?;
                let action = json!({
                    "op": "delete", "chat_id": chat_id, "message_id": message_id, "metadata": known,
                });
                order(bot, &chat, &action).await
            };
            match except(work.await)? {
                Ok(result) => Ok(result.get("success").is_some_and(is_true)),
                Err(error) => {
                    log_error(bot, FILE, "debug", "relay delete_message failed", &error).await?;
                    Ok(false)
                }
            }
        }
    ),
    bot!(
        "send_typing",
        |bot, chat_id: Value, metadata: Option<Known>| async {
            if !has_line(bot).await? {
                return Ok(());
            }
            let phrases: Option<Known> = bot.known_field("_status_text").await?;
            let phrase = phrases.and_then(|phrases| phrases.get(&str_of(&chat_id)).cloned());
            let phrase = phrase.filter(is_true).as_ref().map(str_of);
            typing(bot, &chat_id, metadata, phrase, "send_typing").await
        }
    ),
    bot!(
        "stop_typing",
        |bot, chat_id: Value, metadata: Option<Known>| async {
            let app = app_of(bot, &str_of(&chat_id)).await?;
            // The sign ends itself in the other chat apps, and an empty one would start it again.
            if app.is_none_or(|app| app != "slack") || !has_line(bot).await? {
                return Ok(());
            }
            typing(bot, &chat_id, metadata, Some(String::new()), "stop_typing").await
        }
    ),
    bot!("_typing_frame", |bot,
                           chat_id: Value,
                           metadata: Option<Known>,
                           content: Option<String>,
                           lane: String| async {
        typing(bot, &chat_id, metadata, content, &lane).await
    }),
    bot!("get_chat_info", |bot, chat_id: Value| async {
        let chat = str_of(&chat_id);
        let able = Able::of_chat(bot, &chat, None);
        if !has_line(bot).await? || !able.await?.can("get_chat_info") {
            return Ok(json!({"name": chat_id, "type": "dm"}));
        }
        bot.call("_transport.get_chat_info", [chat_id]).await
    }),
    bot!(
        "send_follow_up",
        |bot, session_key: String, kind: Value, content: Value, metadata: Option<Known>| async {
            if !has_line(bot).await? {
                return Ok(failed("no transport"));
            }
            // A kind such as `discord.reply` names its chat app first.
            let app = kind.as_str().and_then(|kind| Some(kind.split_once('.')?.0));
            let mut app = app.filter(|app| !app.is_empty());
            if let Some(name) = app
                && !bot.call::<bool>("fronts_platform", [name]).await?
            {
                app = None;
            }
            let mut known = metadata.unwrap_or_default();
            if !is_set(&known, "profile")
                && let Some(profile) = profile_in(bot, &session_key).await?
            {
                known.insert("profile".to_owned(), json!(profile));
            }
            let action = json!({
                "op": "follow_up", "session_key": session_key, "kind": kind, "content": content, "metadata": known,
            });
            let named = json!({"platform": app});
            let result: Value = bot
                .call_named("_transport.send_follow_up", [action], named)
                .await?;
            if is_refused(&result) {
                note_refusal(bot, "follow_up", &session_key, &result).await?;
            }
            Ok(whole(result))
        }
    ),
];

struct Message<'b> {
    chat: &'b Value,
    text: &'b Value,
    reply_to: Value,
    known: Known,
}

/// `SendResult` with the whole answer of the connector.
fn whole(result: Value) -> Value {
    let mut fields = answer_of(&result);
    fields.insert("raw_response".to_owned(), result);
    sent(&Value::Object(fields))
}

async fn send(
    bot: &Live<'_>,
    chat_id: &Value,
    text: &Value,
    reply_to: Value,
    mut known: Known,
) -> Step<Value> {
    let chat = str_of(chat_id);
    let app = known
        .shift_remove("_relay_logical_platform")
        .filter(is_true);
    let is_between = known.shift_remove("_interim_send");
    let is_between = is_between.is_some_and(|is_between| is_true(&is_between));
    if let Some(fields) = absorb(bot, chat_id, text, &known, is_between).await? {
        return Ok(sent(&Value::Object(fields)));
    }
    if let Some(app) = app {
        let app = str_of(&name_of(&app));
        let message = Message {
            chat: chat_id,
            text,
            reply_to,
            known,
        };
        return send_to(bot, &app, message, false).await;
    }
    if !has_line(bot).await? {
        return Ok(failed("no transport"));
    }
    let reply_to = prepare(bot, &chat, reply_to, &mut known).await?;
    let known = text_data(bot, &chat, Some(known)).await?;
    let action = json!({
        "op": "send", "chat_id": chat_id, "content": text, "reply_to": reply_to, "metadata": known,
    });
    let result = order(bot, &chat, &action).await?;
    except(note_topic(bot, &chat, &result).await)?.ok();
    if let Some(waiter) = bot.make(&format!("{WAITERS}.get"), [&chat]).await? {
        waiter.call::<Value>("set", ()).await?;
    }
    Ok(sent(&Value::Object(answer_of(&result))))
}

/// The connector can open a topic for the answer. The gateway gives it a better name later.
async fn note_topic(bot: &Live<'_>, chat: &str, result: &Value) -> Step<()> {
    let word = |name: &str| result.get(name).filter(|word| is_true(word)).map(str_of);
    if let (Some(topic), Some(name)) = (word("thread_id"), word("auto_thread_name")) {
        let items = (topic, name);
        bot.put(TOPICS, chat, Tuple { items }).await?;
        drop_oldest(&bot.part(TOPICS).await?, 256).await?;
    }
    Ok(())
}

/// Sends to a chat app that somebody named. A timed job has no message of a person from which the adapter can know the
/// chat app.
async fn send_to(bot: &Live<'_>, app: &str, message: Message<'_>, is_again: bool) -> Step<Value> {
    if !bot.call::<bool>("fronts_platform", [app]).await? {
        return Ok(failed(format!("relay does not front platform {app}")));
    }
    let mut known = message.known;
    let is_between = known.shift_remove("_interim_send");
    let is_between = is_between.is_some_and(|is_between| is_true(&is_between));
    if !is_again {
        let fields = absorb(bot, message.chat, message.text, &known, is_between).await?;
        if let Some(fields) = fields {
            return Ok(sent(&Value::Object(fields)));
        }
    }
    if !has_line(bot).await? {
        return Ok(failed("no transport"));
    }
    known.extend(hints(bot, app).await?);
    let known = formatted_for(bot, app, Some(known)).await?;
    let mut known = known.unwrap_or_default();
    let chat = str_of(message.chat);
    if !is_again {
        known = with_scope(bot, &chat, known, Some(app)).await?;
    }
    let action = json!({
        "op": "send", "chat_id": message.chat, "content": message.text, "reply_to": message.reply_to,
        "metadata": known,
    });
    Ok(whole(order_to(bot, &chat, &action, Some(app)).await?))
}

/// The topic that the connector opens for the next answer.
async fn topic_of_answer(bot: &Live<'_>, chat: &str, limit: &Value) -> Step<Value> {
    let topic = || bot.call::<Value>("auto_thread_info_for_chat", [chat]);
    let known = topic().await?;
    if !known.is_null() {
        return Ok(known);
    }
    let get = format!("{WAITERS}.get");
    let waiter = if let Some(waiter) = bot.make(&get, [chat]).await? {
        waiter
    } else {
        let waiter = own(bot, "asyncio.Event").part_of("", ()).await?;
        bot.put(WAITERS, chat, &waiter).await?;
        waiter
    };
    let work = async {
        let answer = waiter.later("wait", ()).await?;
        own(bot, "asyncio.wait_for")
            .call::<Value>("", (answer, limit))
            .await
    };
    let done = work.await;
    if let Some(known) = bot.make(&get, [chat]).await?
        && known.same(&waiter).await?
    {
        bot.call::<Value>(&format!("{WAITERS}.pop"), (chat, Value::Null))
            .await?;
    }
    match done {
        Err(error) if error.is("builtins:TimeoutError") => Ok(Value::Null),
        done => {
            done?;
            topic().await
        }
    }
}

/// Shows that the bot writes. It never ends a turn.
async fn typing(
    bot: &Live<'_>,
    chat_id: &Value,
    known: Option<Known>,
    text: Option<String>,
    lane: &str,
) -> Step<()> {
    let chat = str_of(chat_id);
    let known = with_status(bot, &chat, known.unwrap_or_default(), Value::Null).await?;
    let known = with_scope(bot, &chat, known, None).await?;
    let mut action = json!({"op": "typing", "chat_id": chat_id, "metadata": known});
    if let Some(text) = text {
        action["content"] = json!(text);
    }
    if let Err(error) = except(order(bot, &chat, &action).await)? {
        let text = format!("relay {lane} failed for {chat}");
        log_error(bot, FILE, "debug", &text, &error).await?;
    }
    Ok(())
}
