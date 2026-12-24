//! What the bot sends through the bridge to WhatsApp: texts, files, polls, places, and that it is typing.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::incoming::Kind;
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::{Step, except},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Truth, Tuple, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp.adapter:WhatsAppAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_bridge_url", |bot, path: String| async {
        let port: Value = bot.field("_bridge_port").await?;
        Ok(format!("http://127.0.0.1:{}/{path}", str_of(&port)))
    }),
    app!("_bridge_unavailable", |bot| async {
        if !is_connected(bot).await? {
            return Ok(json!("Not connected"));
        }
        let problem: Value = bot.call("_check_managed_bridge_exit", ()).await?;
        Ok(Some(problem).filter(is_true).unwrap_or_default())
    }),
    app!(
        "_post_bridge_message",
        |bot, path: String, payload: Value, timeout: Value| async {
            match except(post(bot, &path, payload, &timeout).await)? {
                Ok(Answer::Taken(answer)) => {
                    let id = answer.call::<Value>("get", ["messageId"]).await;
                    Ok(match except(id)? {
                        Ok(id) => sent(
                            &json!({"success": true, "message_id": id, "raw_response": answer}),
                        ),
                        Err(error) => failed(error.text()),
                    })
                }
                Ok(Answer::Refused(text)) => Ok(failed(text)),
                Err(error) => Ok(failed(error.text())),
            }
        }
    ),
    app!("send", |bot,
                  chat_id: Value,
                  content: Option<String>,
                  reply_to: Value| async {
        let Some(text) = content.filter(|text| !strip(text).is_empty()) else {
            return Ok(sent(&json!({"success": true, "message_id": null})));
        };
        let chat = address(bot, &chat_id).await?;
        caught(send(bot, &chat, &text, &reply_to).await)
    }),
    app!("edit_message", |bot,
                          chat_id: Value,
                          message_id: Value,
                          content: Value| async {
        let edit = async {
            let chat = address(bot, &chat_id).await?;
            let text = json!({"chatId": chat, "messageId": message_id, "message": content});
            let answer = post(bot, "edit", text, &json!(15)).await?;
            Ok(match answer {
                Answer::Taken(_) => sent(&json!({"success": true, "message_id": message_id})),
                Answer::Refused(text) => failed(text),
            })
        };
        caught(edit.await)
    }),
    app!(
        "_send_media_to_bridge",
        |bot,
         chat_id: Value,
         file_path: String,
         media_type: String,
         caption: Value,
         file_name: Value| async {
            if !Path::new(&file_path).exists() {
                return Ok(json!(failed(format!("File not found: {file_path}"))));
            }
            let chat = address(bot, &chat_id).await?;
            let mut file = map(&json!({
                "chatId": chat, "filePath": file_path, "mediaType": media_type,
            }));
            add(
                &mut file,
                &[("caption", &caption), ("fileName", &file_name)],
            );
            let named = json!({"timeout": 120});
            let result = bot
                .part_of_named("_post_bridge_message", ("send-media", file), named)
                .await?;
            remember(bot, &chat, &file_path, &media_type, &result).await?;
            Ok(json!(result))
        }
    ),
    app!(
        "send_poll",
        |bot, chat_id: Value, question: Value, options: Value, selectable_count: Value| async {
            let options = if is_true(&options) {
                options
            } else {
                json!([])
            };
            let options = bot.other("builtins:list").part_of("", [options]).await?;
            let poll = json!({
                "chatId": address(bot, &chat_id).await?, "question": question, "options": options,
                "selectableCount": selectable_count,
            });
            pass(bot, "send-poll", poll).await
        }
    ),
    app!("send_clarify", |bot,
                          chat_id: Value,
                          question: Value,
                          choices: Option<Vec<Value>>,
                          clarify_id: Value,
                          session_key: Value,
                          metadata: Value| async {
        let clean = choices.iter().flatten().map(str_of);
        let clean: Vec<String> = clean
            .map(|choice| strip(&choice).to_owned())
            .filter(|choice| !choice.is_empty())
            .collect();
        if (2..=MOST_ANSWERS).contains(&clean.len()) {
            let text = strip(&text_of(Some(&question))).to_owned();
            let named = json!({"selectable_count": 1});
            let result = bot
                .part_of_named("send_poll", (&chat_id, text, clean), named)
                .await?;
            if result.field::<Truth>("success").await?.0 {
                return Ok(json!(result));
            }
            let (name, error): (String, Value) =
                (bot.field("name").await?, result.field("error").await?);
            tracing::warn!(
                "[{name}] Native WhatsApp clarify poll failed; falling back to text: {}",
                str_of(&error)
            );
        }
        let ask = bot.other("gateway.platforms.base:BasePlatformAdapter.send_clarify");
        let named = json!({
            "chat_id": chat_id, "question": question, "choices": choices, "clarify_id": clarify_id,
            "session_key": session_key, "metadata": metadata,
        });
        Ok(json!(ask.make_named("", [bot], named).await?))
    }),
    app!("send_location", |bot,
                           chat_id: Value,
                           latitude: Value,
                           longitude: Value,
                           name: Value,
                           address: Value| async {
        let place = async {
            let float = bot.other("builtins:float");
            let mut place = map(&json!({"chatId": self::address(bot, &chat_id).await?}));
            for (key, value) in [("latitude", &latitude), ("longitude", &longitude)] {
                place.insert(key.into(), float.call("", [value]).await?);
            }
            Ok(place)
        };
        let mut place = match except(place.await)? {
            Ok(place) => place,
            Err(error) => return Ok(failed(error.text())),
        };
        add(&mut place, &[("name", &name), ("address", &address)]);
        pass(bot, "send-location", place.into()).await
    }),
    app!("send_image", |bot,
                        chat_id: Value,
                        image_url: Value,
                        caption: Value,
                        reply_to: Value,
                        metadata: Value| async {
        let send = async {
            let load = "plugins.platforms.whatsapp.adapter:cache_image_from_url";
            let path: Value = bot.function(load, [&image_url]).await?;
            bot.make("_send_media_to_bridge", (&chat_id, path, "image", &caption))
                .await
        };
        if let Ok(result) = except(send.await)? {
            return Ok(result);
        }
        let send = bot.other("gateway.platforms.base:BasePlatformAdapter.send_image");
        send.make("", (bot, chat_id, image_url, caption, reply_to, metadata))
            .await
    }),
    app!(
        "send_image_file",
        |bot, chat_id: Value, image_path: Value, caption: Value| {
            bot.make(
                "_send_media_to_bridge",
                (chat_id, image_path, "image", caption),
            )
        }
    ),
    app!("send_video", |bot,
                        chat_id: Value,
                        video_path: Value,
                        caption: Value| {
        bot.make(
            "_send_media_to_bridge",
            (chat_id, video_path, "video", caption),
        )
    }),
    app!("send_voice", |bot,
                        chat_id: Value,
                        audio_path: Value,
                        caption: Value,
                        reply_to: Value,
                        is_voice: Value| async {
        // The bridge makes a voice message from each sound. Music goes out as a file with a name.
        if is_voice == false {
            let named = json!({"caption": caption, "reply_to": reply_to});
            return bot
                .make_named("send_document", (chat_id, audio_path), named)
                .await;
        }
        bot.make(
            "_send_media_to_bridge",
            (chat_id, audio_path, "audio", caption),
        )
        .await
    }),
    app!(
        "send_document",
        |bot, chat_id: Value, file_path: String, caption: Value, file_name: Value| async {
            let name = if is_true(&file_name) {
                file_name
            } else {
                file_path.rsplit('/').next().unwrap_or_default().into()
            };
            let args = (chat_id, &file_path, "document", caption, name);
            bot.make("_send_media_to_bridge", args).await
        }
    ),
    app!("send_typing", |bot, chat_id: Value| async {
        let problem: Value = bot.call("_bridge_unavailable", ()).await?;
        if is_true(&problem) {
            return Ok(());
        }
        let tell = async {
            let limit = bot.other("aiohttp:ClientTimeout");
            let limit = limit.part_of_named("", (), json!({"total": 5})).await?;
            let url: Value = bot.call("_bridge_url", ["typing"]).await?;
            let named =
                json!({"json": {"chatId": address(bot, &chat_id).await?}, "timeout": limit});
            // The end of the scope closes the connection at once.
            let answer = bot.open("_http_session.post", [url], named).await?;
            answer.leave(Ok(())).await
        };
        except(tell.await).map(drop)
    }),
    app!("get_chat_info", |bot, chat_id: Value| async {
        if !is_connected(bot).await? {
            return Ok(json!({"name": "Unknown", "type": "dm"}));
        }
        let problem: Value = bot.call("_check_managed_bridge_exit", ()).await?;
        if !is_true(&problem) {
            match except(chat(bot, &chat_id).await)? {
                Ok(Some(about)) => return Ok(about),
                Ok(None) => {}
                Err(error) => {
                    let (chat, error) = (str_of(&chat_id), error.text());
                    tracing::debug!("Could not get WhatsApp chat info for {chat}: {error}");
                }
            }
        }
        Ok(json!({"name": chat_id, "type": "dm"}))
    }),
    app!("_send_read_receipt", |bot, data: Value| async {
        let key = data.get("readReceiptKey").unwrap_or(&Value::Null);
        if !bot.field::<Truth>("_send_read_receipts").await?.0
            || !has_session(bot).await?
            || !key.is_object()
        {
            return Ok(());
        }
        let name: String = bot.field("name").await?;
        match except(status(bot, "read", json!({"key": key}), 5).await)? {
            Ok(200) => {}
            Ok(status) => {
                tracing::warn!("[{name}] WhatsApp read receipt failed with HTTP {status}");
            }
            Err(error) => {
                tracing::warn!("[{name}] WhatsApp read receipt failed: {}", error.text());
            }
        }
        Ok(())
    }),
];

/// WhatsApp takes no poll with more answers.
const MOST_ANSWERS: usize = 12;
/// The seconds between two parts of a long text.
const PAUSE: f64 = 0.3;

fn map(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// Adds the values that are there.
fn add(to: &mut Map<String, Value>, fields: &[(&str, &Value)]) {
    for (name, value) in fields {
        if is_true(value) {
            to.insert((*name).to_owned(), (*value).clone());
        }
    }
}

/// The answer for the gateway, also when something broke on the way.
fn caught(result: Step<Value>) -> Step<Value> {
    Ok(match except(result)? {
        Ok(result) => result,
        Err(error) if error.is("ferrmes:for_python") => return Err(error),
        Err(error) => failed(error.text()),
    })
}

async fn is_connected(bot: &Live<'_>) -> Step<bool> {
    Ok(bot.field::<Truth>("_running").await?.0 && has_session(bot).await?)
}

async fn has_session(bot: &Live<'_>) -> Step<bool> {
    match bot.child("_http_session").await? {
        Some(session) => session.is_true().await,
        None => Ok(false),
    }
}

/// The address of a chat, as the bridge wants it.
async fn address(bot: &Live<'_>, chat: &Value) -> Step<String> {
    let find = "plugins.platforms.whatsapp.adapter:to_whatsapp_jid";
    bot.function(find, [chat]).await
}

/// What the bridge says to a request.
enum Answer<'a> {
    Taken(Live<'a>),
    Refused(Value),
}

async fn post<'a>(bot: &Live<'a>, path: &str, content: Value, limit: &Value) -> Step<Answer<'a>> {
    let named = json!({"json": content});
    let scope = bot
        .open("_bridge_req", ("post", path, limit), named)
        .await?;
    let answer = async {
        let answer = scope.object()?;
        if answer.field::<Value>("status").await? == 200 {
            if path == "edit" {
                return Ok(Answer::Taken(answer));
            }
            return answer.part_of("json", ()).await.map(Answer::Taken);
        }
        answer.call("text", ()).await.map(Answer::Refused)
    };
    let answer = answer.await;
    scope.leave(answer).await
}

async fn status(bot: &Live<'_>, path: &str, content: Value, limit: u8) -> Step<i64> {
    let named = json!({"json": content});
    let scope = bot
        .open("_bridge_req", ("post", path, limit), named)
        .await?;
    let status = async { scope.object()?.field("status").await };
    let status = status.await;
    scope.leave(status).await
}

/// Sends something small and gives the answer of the bridge back.
async fn pass(bot: &Live<'_>, path: &str, content: Value) -> Step<Value> {
    let named = json!({"timeout": 30});
    let result = bot
        .make_named("_post_bridge_message", (path, content), named)
        .await?;
    Ok(json!(result))
}

/// Sends a text in parts of the right size, one after the other. Only the first one quotes another message.
async fn send(bot: &Live<'_>, chat: &str, text: &str, quoted: &Value) -> Step<Value> {
    let text: Value = bot.call("format_message", [text]).await?;
    let most: Value = bot.call("_outgoing_chunk_limit", ()).await?;
    let parts: Vec<Value> = bot.call("truncate_message", (text, most)).await?;
    let mut ids = Vec::new();
    let mut last = Value::Null;
    for (index, part) in parts.iter().enumerate() {
        let mut content = json!({"chatId": chat, "message": part});
        if index == 0 && is_true(quoted) {
            content["replyTo"] = quoted.clone();
        }
        let named = json!({"timeout": 30});
        let result = bot
            .part_of_named("_post_bridge_message", ("send", content), named)
            .await?;
        if !result.field::<Truth>("success").await?.0 {
            return Ok(failed(result.field::<Value>("error").await?));
        }
        last = result.field("message_id").await?;
        if is_true(&last) {
            ids.push(str_of(&last));
        }
        if parts.len() > 1 {
            let sleep = "plugins.platforms.whatsapp.adapter:asyncio.sleep";
            bot.function::<Value>(sleep, [PAUSE]).await?;
        }
    }
    let items = &ids[..ids.len().saturating_sub(1)];
    Ok(sent(&json!({
        "success": true, "message_id": last, "continuation_message_ids": Tuple { items },
        "raw_response": {"message_ids": ids},
    })))
}

/// Notes the file of a message. When a person quotes it later, WhatsApp sends only a small picture of it.
async fn remember(
    bot: &Live<'_>,
    chat: &str,
    path: &str,
    kind: &str,
    result: &Live<'_>,
) -> Step<()> {
    if !result.field::<Truth>("success").await?.0 {
        return Ok(());
    }
    let id: Value = result.field("message_id").await?;
    if !is_true(&id) {
        return Ok(());
    }
    let guess = "plugins.platforms.whatsapp.adapter:mimetypes.guess_type";
    let Tuple { items: (mime, _) }: Tuple<(Option<String>, Value)> =
        bot.function(guess, [path]).await?;
    let normal = || {
        let kind = match kind {
            "image" => Kind::Photo,
            "video" => Kind::Video,
            "audio" => Kind::Voice,
            _ => return None,
        };
        kind.file().map(|(_, mime)| mime.to_owned())
    };
    let mime = mime.filter(|mime| !mime.is_empty()).or_else(normal);
    let mime = mime.unwrap_or_else(|| "application/octet-stream".to_owned());
    let note = "gateway.rich_sent_store:record_media_async";
    let file = Tuple {
        items: (path, mime),
    };
    bot.function(note, (chat, id, [file])).await
}

/// The name and the people of a chat, or nothing if the bridge does not know it.
async fn chat(bot: &Live<'_>, id: &Value) -> Step<Option<Value>> {
    let path = format!("chat/{}", address(bot, id).await?);
    let scope = bot
        .open("_bridge_req", ("get", path, 10), json!({}))
        .await?;
    let about = async {
        let answer = scope.object()?;
        if answer.field::<Value>("status").await? != 200 {
            return Ok(None);
        }
        let data: Value = answer.call("json", ()).await?;
        let data = data.as_object().ok_or_else(for_python)?;
        let is_group = data.get("isGroup").is_some_and(is_true);
        Ok(Some(json!({
            "name": data.get("name").unwrap_or(id), "type": if is_group { "group" } else { "dm" },
            "participants": data.get("participants").unwrap_or(&json!([])),
        })))
    };
    let about = about.await;
    scope.leave(about).await
}
