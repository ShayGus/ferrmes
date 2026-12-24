//! What the bot sends to a chat of `SimpleX`.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    words::{command_for, name_of},
};
use crate::gateway::{
    apps::{
        text::{ending, text_of},
        things::{failed, result},
    },
    commands::{
        function,
        step::{Step, except},
    },
    pattern::{Pattern, group},
    python::{first_letters, is_true, json_dumps, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._make_corr_id",
        |call| { new_mark(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._send_ws",
        |call| {
            let content: Value = call.get("payload")?;
            write(&Live::argument(&call, "self"), &content).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._send_fire_and_forget",
        |call| {
            let command: String = call.get("command")?;
            order(&Live::argument(&call, "self"), &command).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._send_command",
        |call| {
            let command: String = call.get("command")?;
            ask(&Live::argument(&call, "self"), &command).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._send_items",
        |call| {
            let (chat, items): (String, Value) = (call.get("chat_id")?, call.get("items")?);
            let problem: String = call.get("error")?;
            let me = Live::argument(&call, "self");
            async {
                let command = command_for(&chat, &items)?;
                let answer: Value = me.call("_send_command", [command]).await?;
                Step::Ok(if answer.is_null() {
                    failed(&problem)
                } else {
                    result(json!({"success": true}))
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send",
        |call| {
            let (chat, content): (String, String) = (call.get("chat_id")?, call.get("content")?);
            send(&Live::argument(&call, "self"), &chat, &content).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.list_channels",
        |call| { chats(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_image",
        |call| {
            let address: String = call.get("image_url")?;
            picture(&Live::argument(&call, "self"), &address).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_image_file",
        |call| {
            let path: AnyText = call.get("image_path")?;
            let me = Live::argument(&call, "self");
            let args = (me.given("chat_id"), format!("file://{}", path.0));
            me.call_named::<Value>("send_image", args, json!({"caption": me.given("caption")}))
                .await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_video",
        |call| {
            let me = Live::argument(&call, "self");
            let args = (me.given("chat_id"), me.given("video_path"));
            me.call_named::<Value>(
                "send_document",
                args,
                json!({"caption": me.given("caption")}),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_document",
        |call| {
            let path: AnyText = call.get("file_path")?;
            let text = text_of(Some(&call.get("caption")?));
            let me = Live::argument(&call, "self");
            async {
                if !is_there(&path.0).await {
                    return Ok(failed("File not found"));
                }
                let content = json!({"type": "file", "text": text});
                let item = json!({"filePath": path.0, "msgContent": content});
                send_item(&me, item, "Failed to send document").await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.send_voice",
        |call| {
            let path: AnyText = call.get("audio_path")?;
            let text = text_of(Some(&call.get("caption")?));
            let time: Value = call.get("duration")?;
            let me = Live::argument(&call, "self");
            async {
                if !is_there(&path.0).await {
                    return Ok(failed("Voice file not found"));
                }
                let content = json!({"type": "voice", "text": text, "duration": time});
                let item = json!({"msgContent": content, "fileSource": {"filePath": path.0}});
                send_item(&me, item, "Failed to send voice message").await
            }
            .await
        }
    ),
];

async fn is_there(path: &str) -> bool {
    !path.is_empty() && tokio::fs::try_exists(path).await.unwrap_or(false)
}

/// A new mark for a command. The program puts it into its answer.
async fn new_mark(me: &Live<'_>) -> Step<String> {
    let number = me.field::<u64>("_corr_counter").await? + 1;
    me.set("_corr_counter", number).await?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let mark = format!("hermes-{number}-{}", now.unwrap_or_default().as_millis());
    let known = me.part("_pending_corr_ids").await?;
    known.call::<IgnoredAny>("add", [&mark]).await?;
    let most: usize = me.field("_max_pending_corr").await?;
    for _ in most..known.length().await? {
        known.call::<IgnoredAny>("pop", ()).await?;
    }
    Ok(mark)
}

fn to_json(content: &Value) -> Step<String> {
    json_dumps(content).map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

/// Writes to the program. `false` means that it did not get the text.
async fn write(me: &Live<'_>, content: &Value) -> Step<bool> {
    let line = match me.child("_ws").await? {
        Some(line) if line.is_true().await? => line,
        _ => {
            tracing::debug!("SimpleX: WS send dropped (not connected)");
            return Ok(false);
        }
    };
    let work = async { line.call::<IgnoredAny>("send", [to_json(content)?]).await };
    if let Err(error) = except(work.await)? {
        tracing::warn!("SimpleX: WS send error: {}", error.text());
        return Ok(false);
    }
    Ok(true)
}

/// Sends a command without waiting for an answer.
async fn order(me: &Live<'_>, command: &str) -> Step<bool> {
    // The mark comes from Python in one step, so that two commands never get the same one.
    let mark: String = me.call("_make_corr_id", ()).await?;
    write(me, &json!({"corrId": mark, "cmd": command})).await
}

/// Sends a command and waits for its answer. `None` means that there is no answer.
async fn ask(me: &Live<'_>, command: &str) -> Step<Option<Value>> {
    let line = match me.child("_ws").await? {
        Some(line) if line.is_true().await? => line,
        _ => {
            tracing::warn!("SimpleX: command sent but WebSocket not connected");
            return Ok(None);
        }
    };
    let mark: String = me.call("_make_corr_id", ()).await?;
    let work = me.other("asyncio:get_event_loop").part_of("", ()).await?;
    let answer = work.later("create_future", ()).await?;
    me.put("_pending_responses", &mark, &answer).await?;
    let work = async {
        let content = to_json(&json!({"corrId": mark, "cmd": command}))?;
        line.call::<IgnoredAny>("send", [content]).await?;
        let named = json!({"timeout": me.given("timeout")});
        me.other(&format!("{HERE}asyncio.wait_for"))
            .call_named("", [answer], named)
            .await
    };
    let shown = first_letters(command, 50);
    match except(work.await)? {
        Ok(answer) => return Ok(Some(answer)),
        Err(error) if error.is("builtins:TimeoutError") => {
            tracing::warn!("SimpleX: command timed out: {shown}");
        }
        Err(error) => tracing::warn!("SimpleX: command failed: {shown} — {}", error.text()),
    }
    drop(
        me.later("_pending_responses.pop", (&mark, Value::Null))
            .await?,
    );
    Ok(None)
}

async fn send(me: &Live<'_>, chat: &str, content: &str) -> Step<Value> {
    static FILE: Pattern = Pattern::new(r"MEDIA:(\S+)", "");
    let paths: Vec<_> = FILE
        .all(content)
        .filter_map(|found| group(&found, 1).map(ToOwned::to_owned))
        .collect();
    let text = if paths.is_empty() {
        content.to_owned()
    } else {
        strip(&FILE.remove(content)).to_owned()
    };
    if !text.is_empty() {
        // The program does not always answer. The bot does not wait for it.
        let items = json!([{"msgContent": {"type": "text", "text": text}}]);
        order(me, &command_for(chat, &items)?).await?;
    }
    for path in paths {
        let end = ending(&path).to_lowercase();
        let is_voice = [".ogg", ".mp3", ".wav", ".m4a", ".opus"].contains(&&*end);
        let method = if is_voice {
            "send_voice"
        } else {
            "send_document"
        };
        let sent = me.part_of(method, (chat, path)).await?;
        if !sent.field::<bool>("success").await? {
            return Ok(json!(sent));
        }
    }
    Ok(result(json!({"success": true})))
}

async fn send_item(me: &Live<'_>, item: Value, problem: &str) -> Step<Value> {
    me.call("_send_items", (me.given("chat_id"), [item], problem))
        .await
}

/// The people and the groups that the bot can write to. `None` means that the program does not answer.
async fn chats(me: &Live<'_>) -> Step<Option<Vec<Value>>> {
    match me.child("_ws").await? {
        Some(line) if line.is_true().await? => {}
        _ => return Ok(None),
    }
    let ask = async |command: &str| {
        me.call_named::<Value>("_send_command", [command], json!({"timeout": 10.0}))
            .await
    };
    let none = Value::from("");
    let people = ask("/contacts").await?;
    if people.is_null() {
        return Ok(None);
    }
    let mut all = Vec::new();
    for person in people["contacts"].as_array().into_iter().flatten() {
        let number = &person["contactId"];
        let name = name_of(person, "profile", &none);
        if !person.is_object() || (number.is_null() && !is_true(&name)) {
            continue;
        }
        let name = str_of(if is_true(&name) { &name } else { number });
        all.push(json!({"id": name, "name": name, "type": "dm"}));
    }
    let groups = ask("/groups").await?;
    for group in groups["groups"].as_array().into_iter().flatten() {
        // Some versions give a list with the group and its numbers.
        let group = group.get(0).unwrap_or(group);
        let Some(number) = group.get("groupId").filter(|number| !number.is_null()) else {
            continue;
        };
        let name = name_of(group, "groupProfile", &none);
        let name = str_of(if is_true(&name) { &name } else { number });
        let id = format!("group:{}", str_of(number));
        all.push(json!({"id": id, "name": name, "type": "group"}));
    }
    Ok(Some(all))
}

async fn picture(me: &Live<'_>, address: &str) -> Step<Value> {
    let path = if let Some(path) = address.strip_prefix("file://") {
        let path = percent_encoding::percent_decode_str(path);
        path.decode_utf8_lossy().into_owned()
    } else {
        let load = me.other(&format!("{HERE}cache_image_from_url"));
        match except(load.call("", [address]).await)? {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!("SimpleX: failed to download image: {}", error.text());
                return Ok(failed(&error.text()));
            }
        }
    };
    if !is_there(&path).await {
        return Ok(failed("Image file not found"));
    }
    let ready = me.call::<Tuple<(String, String)>>("_prepare_image", [path]);
    let (path, small) = match except(ready.await)? {
        Ok(ready) => ready.items,
        Err(error) => {
            let problem = error.text();
            tracing::warn!("SimpleX: failed to prepare image: {problem}");
            return Ok(failed(&format!("Failed to prepare image: {problem}")));
        }
    };
    let caption: Value = me.given("caption").field("").await?;
    let content = json!({"type": "image", "image": small, "text": text_of(Some(&caption))});
    let item = json!({"filePath": path, "msgContent": content});
    send_item(me, item, "Failed to send image").await
}
