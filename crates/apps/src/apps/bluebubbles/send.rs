//! What the bot sends to a chat of iMessage.

use std::time::{SystemTime, UNIX_EPOCH};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    HERE,
    words::{ending_of, hidden, mime_of},
};
use crate::{
    access::app_text::plain_text,
    apps::{
        text::{length, text_of},
        things::{failed, fields, result, table},
    },
    commands::{
        function,
        step::{Step, except, new},
    },
    pattern::Pattern,
    python::{float_text, is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, Object},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send",
        |call| {
            let (chat, content): (String, String) = (call.get("chat_id")?, call.get("content")?);
            let answered: Value = call.get("reply_to")?;
            send(&Live::argument(&call, "self"), &chat, &content, &answered).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._post_message",
        |call| {
            let (path, message): (String, Value) = (call.get("path")?, call.get("payload")?);
            post(&Live::argument(&call, "self"), &path, &message).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._create_chat_for_handle",
        |call| {
            let (person, text): (Value, Value) = (call.get("address")?, call.get("message")?);
            let me = Live::argument(&call, "self");
            let message =
                json!({"addresses": [person], "message": text, "tempGuid": number_of_now()});
            me.call::<Value>("_post_message", ("/api/v1/chat/new", message))
                .await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._resolve_chat_guid",
        |call| {
            let target: Option<String> = call.get("target")?;
            chat_for(&Live::argument(&call, "self"), &target.unwrap_or_default()).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._private_api_chat_call",
        |call| {
            let (action, method): (String, String) = (call.get("action")?, call.get("method")?);
            show(&Live::argument(&call, "self"), &action, &method).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_typing",
        |call| {
            let done = show(&Live::argument(&call, "self"), "typing", "post").await;
            done.map(|_| ())
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.stop_typing",
        |call| {
            let done = show(&Live::argument(&call, "self"), "typing", "delete").await;
            done.map(|_| ())
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.mark_read",
        |call| { show(&Live::argument(&call, "self"), "read", "post").await }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.get_chat_info",
        |call| {
            let chat: Option<String> = call.get("chat_id")?;
            about(&Live::argument(&call, "self"), chat.as_deref()).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._send_attachment",
        |call| {
            let path: AnyText = call.get("file_path")?;
            let name: Option<String> = call.get("filename")?;
            let is_voice: Value = call.get("is_audio_message")?;
            let me = Live::argument(&call, "self");
            send_file(&me, &path.0, name, is_true(&is_voice)).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_image",
        |call| { picture(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_image_file",
        |call| { pass_on(&Live::argument(&call, "self"), "image_path", json!({})).await }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_voice",
        |call| {
            // A normal sound file, such as music, does not become a voice message.
            let is_voice = call.get::<Value>("is_voice")? != json!(false);
            let more = json!({"is_audio_message": is_voice});
            pass_on(&Live::argument(&call, "self"), "audio_path", more).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_video",
        |call| { pass_on(&Live::argument(&call, "self"), "video_path", json!({})).await }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_document",
        |call| {
            let me = Live::argument(&call, "self");
            let more = json!({"filename": me.given("file_name")});
            pass_on(&me, "file_path", more).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.send_animation",
        |call| {
            let me = Live::argument(&call, "self");
            let names = [
                "chat_id",
                "animation_url",
                "caption",
                "reply_to",
                "metadata",
            ];
            me.call::<Value>("send_image", names.map(|name| me.given(name)))
                .await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._download_attachment",
        |call| {
            let (number, file): (String, Map<String, Value>) =
                (call.get("att_guid")?, call.get("att_meta")?);
            keep_file(&Live::argument(&call, "self"), &number, &file).await
        }
    ),
];

/// The letters that stay as they are in an address, as in `quote(text, safe="")`.
const KEPT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');
/// The most chats that the bot remembers.
const MOST_CHATS: usize = 500;

pub(super) fn quote(text: &str) -> String {
    utf8_percent_encode(text, KEPT).to_string()
}

/// A number for a new message, so that the server knows a copy of it. It is
/// `plugins.platforms.bluebubbles.adapter:_temp_guid` of Hermes.
fn number_of_now() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    format!("temp-{}", float_text(now.unwrap_or_default().as_secs_f64()))
}

/// The text of a problem without the password, which is in each address.
pub(super) async fn in_words(me: &Live<'_>, error: &HermesError) -> Step<String> {
    let args = (error, me.given("self.server_url"));
    me.function(&format!("{HERE}_safe_error"), args).await
}

/// Whether Python counts this field as true.
async fn has(me: &Live<'_>, name: &str) -> Step<bool> {
    match me.child(name).await? {
        Some(thing) => thing.is_true().await,
        None => Ok(false),
    }
}

async fn send(me: &Live<'_>, chat: &str, content: &str, answered: &Value) -> Step<Value> {
    static GAP: Pattern = Pattern::new(r"\n\s*\n", "");
    static NUMBER: Pattern = Pattern::new(r"\+\d+", "");
    let text = plain_text(content, true);
    if text.is_empty() {
        return Ok(failed("BlueBubbles send requires text"));
    }
    let names = [
        "MAX_MESSAGE_LENGTH",
        "_private_api_enabled",
        "_helper_connected",
    ];
    let known = fields(me, &names).await?;
    let most = known[0]
        .as_u64()
        .and_then(|most| usize::try_from(most).ok());
    let most = most.ok_or_else(|| {
        HermesError::new("builtins:TypeError", "the length of a message is no number")
    })?;
    let (has_more, has_helper) = (is_true(&known[1]), is_true(&known[2]));
    // Each paragraph is a message of its own.
    let (mut paragraphs, mut from) = (Vec::new(), 0);
    while let Some(gap) = GAP.find_from(&text, from) {
        paragraphs.push(strip(&text[from..gap.start]));
        from = gap.end;
    }
    paragraphs.push(strip(&text[from..]));
    paragraphs.retain(|part| !part.is_empty());
    if paragraphs.is_empty() {
        paragraphs.push(&text);
    }
    let mut parts = Vec::new();
    for part in paragraphs {
        if length(part) <= most {
            parts.push(part.to_owned());
        } else {
            let more: Vec<String> = me.call("truncate_message", (part, most)).await?;
            parts.extend(more);
        }
    }
    let mut last = result(json!({"success": true}));
    for part in parts {
        let known: Value = me.call("_resolve_chat_guid", [chat]).await?;
        if !is_true(&known) {
            if has_more && (chat.contains('@') || NUMBER.fits_at(chat, 0).is_some()) {
                return me.call("_create_chat_for_handle", (chat, part)).await;
            }
            return Ok(failed(&format!(
                "BlueBubbles chat not found for target: {chat}"
            )));
        }
        let mut message = json!({"chatGuid": known, "tempGuid": number_of_now(), "message": part});
        if is_true(answered) && has_more && has_helper {
            message["method"] = "private-api".into();
            message["selectedMessageGuid"] = answered.clone();
            message["partIndex"] = 0.into();
        }
        let sent = me
            .part_of("_post_message", ("/api/v1/message/text", message))
            .await?;
        last = json!(sent);
        if !sent.field::<bool>("success").await? {
            break;
        }
    }
    Ok(last)
}

async fn post(me: &Live<'_>, path: &str, message: &Value) -> Step<Value> {
    let work = async {
        let answer: Value = me.call("_api_post", (path, message)).await?;
        let data = table(&answer)?.get("data").filter(|data| is_true(data));
        let id = match data {
            Some(data) => {
                let data = table(data)?;
                let known = ["guid", "messageGuid"]
                    .iter()
                    .filter_map(|key| data.get(*key));
                known.into_iter().find(|id| is_true(id)).map(str_of)
            }
            None => None,
        };
        let id = id.unwrap_or_else(|| "ok".to_owned());
        Step::Ok(result(
            json!({"success": true, "message_id": id, "raw_response": answer}),
        ))
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => Ok(failed(&in_words(me, &error).await?)),
    }
}

/// Finds the number of a chat by a phone number or a mail address. Only the name of the chat counts: the same person
/// is also in groups, and a private answer must not go to a group.
async fn chat_for(me: &Live<'_>, target: &str) -> Step<Value> {
    let target = strip(target);
    if target.is_empty() {
        return Ok(Value::Null);
    }
    if target.contains(';') {
        return Ok(target.into());
    }
    let known: Value = me.call("_guid_cache.get", [target]).await?;
    if !known.is_null() {
        // Another task can remove the chat between these two steps.
        let kept = me.call::<IgnoredAny>("_guid_cache.move_to_end", [target]);
        drop(except(kept.await)?);
        return Ok(known);
    }
    let search = async {
        let query = json!({"limit": 100, "offset": 0});
        let answer: Value = me.call("_api_post", ("/api/v1/chat/query", query)).await?;
        let chats = table(&answer)?.get("data").and_then(Value::as_array);
        for chat in chats.into_iter().flatten() {
            let chat = table(chat)?;
            let first = |keys: [&str; 2]| {
                let mut values = keys.iter().filter_map(|key| chat.get(*key));
                values.find(|value| is_true(value))
            };
            if first(["chatIdentifier", "identifier"]).is_none_or(|name| name != target) {
                continue;
            }
            let Some(number) = first(["guid", "chatGuid"]) else {
                return Ok(Value::Null);
            };
            me.put("_guid_cache", target, number).await?;
            while me.part("_guid_cache").await?.length().await? > MOST_CHATS {
                me.call_named::<IgnoredAny>("_guid_cache.popitem", (), json!({"last": false}))
                    .await?;
            }
            return Ok(number.clone());
        }
        Step::Ok(Value::Null)
    };
    Ok(except(search.await)?.unwrap_or_default())
}

/// Shows the person that the bot writes or that it has read the message. Only a server with the helper can do this.
async fn show(me: &Live<'_>, action: &str, method: &str) -> Step<bool> {
    let names = ["_private_api_enabled", "_helper_connected"];
    if !fields(me, &names).await?.iter().all(is_true) || !has(me, "client").await? {
        return Ok(false);
    }
    let work = async {
        let chat: Value = me.call("_resolve_chat_guid", [me.given("chat_id")]).await?;
        if !is_true(&chat) {
            return Ok(false);
        }
        let path = format!("/api/v1/chat/{}/{action}", quote(&str_of(&chat)));
        // The address has the password, so it goes from Python to Python.
        let address = me.part_of("_api_url", [path]).await?;
        me.call_named::<IgnoredAny>(
            &format!("client.{method}"),
            [address],
            json!({"timeout": 5}),
        )
        .await?;
        Step::Ok(true)
    };
    Ok(except(work.await)?.unwrap_or(false))
}

async fn about(me: &Live<'_>, chat: Option<&str>) -> Step<Value> {
    let is_group = chat.is_some_and(|chat| chat.contains(";+;"));
    let mut info = json!({"name": chat, "type": if is_group { "group" } else { "dm" }});
    let work = async {
        let number: Value = me.call("_resolve_chat_guid", [chat]).await?;
        if !is_true(&number) {
            return Ok(());
        }
        let path = format!("/api/v1/chat/{}?with=participants", quote(&str_of(&number)));
        let answer: Value = me.call("_api_get", [path]).await?;
        let Some(data) = answer.get("data") else {
            return Ok(());
        };
        let data = table(data)?;
        let names = ["displayName", "chatIdentifier"];
        let mut names = names.iter().filter_map(|key| data.get(*key));
        if let Some(name) = names.find(|name| is_true(name)) {
            info["name"] = name.clone();
        }
        let mut people = Vec::new();
        let all = data.get("participants").and_then(Value::as_array);
        for person in all.into_iter().flatten() {
            let address = text_of(table(person)?.get("address"));
            people.push(strip(&address).to_owned());
        }
        people.retain(|address| !address.is_empty());
        if !people.is_empty() {
            info["participants"] = json!(people);
        }
        Step::Ok(())
    };
    // The bot shows what it knows.
    drop(except(work.await)?);
    Ok(info)
}

/// Gives a file to the common step for all files.
async fn pass_on(me: &Live<'_>, path: &str, mut more: Value) -> Step<Value> {
    more["caption"] = json!(me.given("caption"));
    let args = (me.given("chat_id"), me.given(path));
    me.call_named("_send_attachment", args, more).await
}

async fn picture(me: &Live<'_>) -> Step<Value> {
    let (chat, address, caption) = (
        me.given("chat_id"),
        me.given("image_url"),
        me.given("caption"),
    );
    let work = async {
        let load = "gateway.platforms.base:cache_image_from_url";
        let path: Value = me.function(load, [&address]).await?;
        let named = json!({"caption": caption});
        me.call_named("_send_attachment", (&chat, path), named)
            .await
    };
    if let Ok(sent) = except(work.await)? {
        return Ok(sent);
    }
    let args = (me, &chat, &address, &caption, me.given("reply_to"));
    me.function(&format!("{HERE}BasePlatformAdapter.send_image"), args)
        .await
}

async fn send_file(me: &Live<'_>, path: &str, name: Option<String>, is_voice: bool) -> Step<Value> {
    if !has(me, "client").await? {
        return Ok(failed("Not connected"));
    }
    if !tokio::fs::metadata(path)
        .await
        .is_ok_and(|file| file.is_file())
    {
        return Ok(failed(&format!("File not found: {path}")));
    }
    let chat: Value = me.call("_resolve_chat_guid", [me.given("chat_id")]).await?;
    if !is_true(&chat) {
        let chat: Value = me.given("chat_id").field("").await?;
        return Ok(failed(&format!("Chat not found: {}", str_of(&chat))));
    }
    let name = name.filter(|name| !name.is_empty());
    let name = name.as_deref().unwrap_or_else(|| {
        let start = path.rfind('/').map_or(0, |at| at + 1);
        &path[start..]
    });
    match except(upload(me, path, &chat, name, is_voice).await)? {
        Ok(sent) => Ok(sent),
        Err(error) => Ok(failed(&in_words(me, &error).await?)),
    }
}

async fn upload(
    me: &Live<'_>,
    path: &str,
    chat: &Value,
    name: &str,
    is_voice: bool,
) -> Step<Value> {
    // The bytes stay in Python, because its library sends them.
    let read = Object::name("pathlib:Path.read_bytes");
    let file = new("pathlib:Path", [path], json!({}));
    let content = me
        .other("asyncio:to_thread")
        .part_of("", (read, file))
        .await?;
    let mut form =
        json!({"chatGuid": chat, "name": name, "tempGuid": Uuid::new_v4().simple().to_string()});
    if is_voice {
        form["isAudioMessage"] = "true".into();
    }
    let address = me
        .part_of("_api_url", ["/api/v1/message/attachment"])
        .await?;
    let named = json!({
        "data": form, "timeout": 120,
        "files": {"attachment": {"$tuple": [name, content, "application/octet-stream"]}},
    });
    let answer = me.part_of_named("client.post", [address], named).await?;
    answer.call::<IgnoredAny>("raise_for_status", ()).await?;
    let answer: Value = answer.call("json", ()).await?;
    let caption: Value = me.given("caption").field("").await?;
    if is_true(&caption) {
        me.call::<IgnoredAny>("send", (me.given("chat_id"), caption))
            .await?;
    }
    let content = table(&answer)?;
    if content.get("status").is_some_and(|status| *status == 200) {
        let id = content.get("data").and_then(|data| data.get("guid"));
        return Ok(result(
            json!({"success": true, "message_id": id, "raw_response": answer}),
        ));
    }
    let problem = content.get("message").cloned();
    let problem = problem.unwrap_or_else(|| "Attachment upload failed".into());
    Ok(result(json!({"success": false, "error": problem})))
}

/// Loads a file of a message into the store of the gateway.
async fn keep_file(me: &Live<'_>, number: &str, file: &Map<String, Value>) -> Step<Option<Value>> {
    // Dots would change the address of the call, and another part of the server would get the password.
    if [".", ".."].contains(&number) || !has(me, "client").await? {
        return Ok(None);
    }
    let work = async {
        let path = format!("/api/v1/attachment/{}/download", quote(number));
        let address = me.part_of("_api_url", [path]).await?;
        let named = json!({"timeout": 60, "follow_redirects": true});
        let answer = me.part_of_named("client.get", [address], named).await?;
        answer.call::<IgnoredAny>("raise_for_status", ()).await?;
        let content = answer.part("content").await?;
        let store = async |kind: &str, name: &str| {
            let store = format!("{HERE}cache_{kind}_from_bytes_async");
            me.function::<Value>(&store, (&content, name)).await
        };
        let mime = mime_of(file);
        if mime.starts_with("image/") {
            return store("image", ending_of(&mime)).await;
        }
        if mime.starts_with("audio/") {
            return store("audio", ending_of(&mime)).await;
        }
        let name = text_of(file.get("transferName"));
        if name.is_empty() {
            let number = Uuid::new_v4().simple().to_string();
            return store("document", &format!("file_{}", &number[..8])).await;
        }
        store("document", &name).await
    };
    match except(work.await)? {
        Ok(path) => Ok(Some(path)),
        Err(error) => {
            tracing::warn!(
                "[bluebubbles] failed to download attachment {}: {}",
                hidden(number),
                in_words(me, &error).await?
            );
            Ok(None)
        }
    }
}
