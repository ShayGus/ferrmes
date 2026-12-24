//! What people write to the bot in LINE.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    words::{may_write, message, messages, place_of},
};
use crate::gateway::{
    apps::{
        text::{inert, text_of},
        things::fields,
    },
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::{NoValue, is_true, parse, repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, Plain, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.line.adapter:LineAdapter._handle_webhook",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let (status, text) = from_the_web(&me).await?;
                me.other("aiohttp.web:Response")
                    .part_of_named("", (), json!({"status": status, "text": text}))
                    .await
                    .map(|answer| json!(answer))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._dispatch_event",
        |call| {
            let event: Value = call.get("event")?;
            take(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._handle_message_event",
        |call| {
            let event: Value = call.get("event")?;
            receive(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._handle_postback_event",
        |call| {
            let event: Value = call.get("event")?;
            pressed(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._download_media",
        |call| {
            let (id, kind): (Value, String) = (call.get("message_id")?, call.get("msg_type")?);
            let name: Option<String> = call.get("filename")?;
            keep_file(&Live::argument(&call, "self"), &id, &kind, name).await
        }
    ),
];

/// The most bytes in a call of LINE. Its calls are small.
const MOST_BYTES: usize = 1_048_576;
/// How long the bot uses the token of a message for a free answer. LINE takes it a little longer.
const TOKEN_SECONDS: f64 = 50.0;

async fn is_connected(me: &Live<'_>) -> Step<bool> {
    me.function("builtins:bool", [me.given("self._client")])
        .await
}

/// Reads a call of LINE, and gives the answer.
async fn from_the_web(me: &Live<'_>) -> Step<(u16, &'static str)> {
    let request = me.given("request");
    let read = async {
        let body = request.part_of("read", ()).await?;
        let content: Bytes = body.field("").await?;
        Step::Ok((body, content.0))
    };
    let (body, content) = match except(read.await)? {
        Ok(read) => read,
        Err(error) => {
            tracing::debug!("LINE: read failed: {}", error.text());
            return Ok((400, "bad request"));
        }
    };
    if content.len() > MOST_BYTES {
        return Ok((413, "payload too large"));
    }
    let mark: Value = request
        .call("headers.get", ("X-Line-Signature", ""))
        .await?;
    // The key goes from Python to Python.
    let args = (body, mark, me.given("self.channel_secret"));
    if !me
        .function::<bool>(&format!("{HERE}verify_line_signature"), args)
        .await?
    {
        return Ok((401, "invalid signature"));
    }
    let Ok(text) = String::from_utf8(content) else {
        return Ok((400, "bad json"));
    };
    let content: Value = match parse(&text) {
        Ok(content) => Plain(content).into(),
        Err(NoValue::OnlyPython) => me.function("json:loads", [text]).await?,
        Err(_) => return Ok((400, "bad json")),
    };
    for event in content["events"].as_array().into_iter().flatten() {
        let done = me.call::<IgnoredAny>("_dispatch_event", [event]).await;
        if let Err(error) = except(done)? {
            tracing::error!("LINE: dispatch_event failed: {}", error.text());
        }
    }
    Ok((200, "ok"))
}

async fn take(me: &Live<'_>, event: &Value) -> Step<()> {
    let none = json!({});
    let source = event.get("source").filter(|source| is_true(source));
    let source = source.unwrap_or(&none);
    let id = text_of(event.get("webhookEventId"));
    // LINE sends an event again when it got no answer.
    if !id.is_empty() && me.call("_dedup.is_duplicate", [&id]).await? {
        tracing::debug!("LINE: ignoring duplicate webhook event {id}");
        return Ok(());
    }
    let names = [
        "_bot_user_id",
        "allow_all",
        "allowed_users",
        "allowed_groups",
        "allowed_rooms",
    ];
    let known = fields(me, &names).await?;
    let [own, is_open, users, groups, rooms] = &known[..] else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "a field is missing",
        ));
    };
    if is_true(own) && source.get("userId") == Some(own) {
        return Ok(());
    }
    let lists = [users.clone(), groups.clone(), rooms.clone()];
    if !may_write(source, is_true(is_open), &lists) {
        tracing::info!("LINE: rejecting unauthorized source {}", repr(source));
        return Ok(());
    }
    let kind = &event["type"];
    match kind.as_str() {
        Some("message") => {
            me.call::<IgnoredAny>("_handle_message_event", [me.given("event")])
                .await?;
        }
        Some("postback") => {
            me.call::<IgnoredAny>("_handle_postback_event", [me.given("event")])
                .await?;
        }
        Some("follow" | "unfollow" | "join" | "leave") => {
            tracing::info!(
                "LINE: lifecycle event {} from {}",
                str_of(kind),
                repr(source)
            );
        }
        _ => tracing::debug!("LINE: ignoring event type {}", repr(kind)),
    }
    Ok(())
}

/// The ending for a file of this kind. A file comes without its name, except a document.
fn ending_for(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "image" => ".jpg",
        "audio" => ".m4a",
        "video" => ".mp4",
        "file" => ".bin",
        _ => return None,
    })
}

/// The text for a message without a text of its own. The words of a sticker and the name of a place are not from the
/// person, so the agent opens no reference in them.
fn text_for(kind: &str, message: &Value) -> String {
    match kind {
        "sticker" => {
            let words = message["keywords"].as_array();
            let words: Vec<_> = words.into_iter().flatten().map(str_of).collect();
            if words.is_empty() {
                "[sticker]".to_owned()
            } else {
                inert(&format!("[sticker: {}]", words.join(", ")))
            }
        }
        "location" => {
            let part = |name: &str| message.get(name).map_or_default(str_of);
            let text = format!("[location: {} {}]", part("title"), part("address"));
            inert(&text)
        }
        _ => format!("[unsupported message type: {kind}]"),
    }
}

async fn receive(me: &Live<'_>, event: &Value) -> Step<()> {
    let message = &event["message"];
    let kind = message.get("type").map_or_default(str_of);
    let id = message.get("id").cloned().unwrap_or_else(|| "".into());
    let source = &event["source"];
    let (chat, chat_kind) = place_of(source);
    let person = source.get("userId").filter(|person| is_true(person));
    let person = person.unwrap_or(&chat);
    let token = event.get("replyToken").filter(|token| is_true(token));
    if let Some(token) = token.filter(|_| is_true(&chat)) {
        let now: Float = me.function(&format!("{HERE}time.time"), ()).await?;
        let kept = json!({"$tuple": [token, now.0 + TOKEN_SECONDS]});
        me.put("_reply_tokens", &chat, kept).await?;
    }
    let (mut paths, mut types) = (Vec::new(), Vec::new());
    let text = if kind == "text" {
        text_of(message.get("text"))
    } else if ending_for(&kind).is_some() {
        let name = ["fileName", "file_name"].iter().find_map(|key| {
            let name = message.get(*key);
            name.filter(|name| is_true(name))
        });
        let named = json!({"filename": name});
        let file: Tuple<(Value, Value)> = me
            .call_named("_download_media", (&id, &kind), named)
            .await?;
        let (path, mime) = file.items;
        if is_true(&path) {
            paths.push(path);
            types.push(mime);
        }
        format!("[{kind}]")
    } else {
        text_for(&kind, message)
    };
    if chat_kind == "dm" && is_connected(me).await? {
        // The sign "is loading". The message goes on without it.
        let sign = me.later("_client.loading", [&chat]).await?;
        me.other(&format!("{HERE}asyncio.create_task"))
            .later("", [sign])
            .await?;
    }
    let named = json!({
        "chat_id": chat, "chat_type": chat_kind, "user_id": person, "user_name": person, "chat_name": chat,
        "message_id": id,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let word = match kind.as_str() {
        "image" => "PHOTO",
        "video" => "VIDEO",
        // A person recorded it, so the bot listens to it.
        "audio" => "VOICE",
        "file" => "DOCUMENT",
        "location" => "LOCATION",
        "sticker" => "STICKER",
        _ => "TEXT",
    };
    let named = json!({
        "text": text, "message_type": me.other(&format!("{HERE}MessageType.{word}")), "source": source,
        "raw_message": me.given("event"), "message_id": id, "media_urls": paths, "media_types": types,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    me.call::<IgnoredAny>("handle_message", [event])
        .await
        .map(|_| ())
}

/// The number of the late answer in the data of a button.
async fn number_in(me: &Live<'_>, event: &Value) -> Step<Option<Value>> {
    let data = text_of(event["postback"].get("data"));
    let data: Value = match parse(&data) {
        Ok(data) => Plain(data).into(),
        Err(NoValue::OnlyPython) => me.function("json:loads", [data]).await?,
        Err(_) => return Ok(None),
    };
    let number = if data["action"] == "show_response" {
        data.get("request_id").cloned()
    } else {
        None
    };
    Ok(Some(number.unwrap_or_else(|| "".into())))
}

/// A person pressed the button for a late answer.
async fn pressed(me: &Live<'_>, event: &Value) -> Step<()> {
    let (chat, _) = place_of(&event["source"]);
    let Some(number) = number_in(me, event).await? else {
        return Ok(());
    };
    let mut entry = if is_true(&number) {
        me.make("_cache.get", [&number]).await?
    } else {
        None
    };
    if let Some(found) = &entry
        && found.field::<Value>("chat_id").await? != chat
    {
        // Another chat that knows the number does not get the answer.
        entry = None;
    }
    let token = event.get("replyToken").filter(|token| is_true(token));
    let Some(token) = token else { return Ok(()) };
    if !is_connected(me).await? {
        return Ok(());
    }
    let text = async |name: &str| me.field::<Value>(name).await.map(|text| str_of(&text));
    let answer = async |messages: &[Value]| {
        let sent = me.call::<IgnoredAny>("_client.reply", (token, messages));
        except(sent.await)
    };
    let forget = async || {
        me.call::<IgnoredAny>("_pending_buttons.pop", (&chat, Value::Null))
            .await
    };
    let Some(entry) = entry else {
        // The next answer must not go to a button that is gone.
        if is_true(&number) {
            let waits: Value = me.call("_pending_buttons.get", [&chat]).await?;
            if waits == number {
                forget().await?;
            }
        }
        if let Err(error) = answer(&[message(&text("expired_text").await?)]).await? {
            tracing::debug!(
                "LINE: postback expired-notice reply failed: {}",
                error.text()
            );
        }
        return Ok(());
    };
    let state: String = entry.field("state.name").await?;
    let content: Value = entry.field("payload").await?;
    let messages = match state.as_str() {
        "READY" => messages(&text_of(Some(&content))),
        "ERROR" if is_true(&content) => vec![message(&str_of(&content))],
        "ERROR" => vec![message(&text("interrupted_text").await?)],
        "DELIVERED" => vec![message(&text("delivered_text").await?)],
        _ => vec![message(&text("pending_text").await?)],
    };
    if let Err(error) = answer(&messages).await? {
        if state != "READY" {
            if state == "ERROR" {
                tracing::warn!("LINE: postback ERROR reply failed: {}", error.text());
            }
            return Ok(());
        }
        tracing::warn!(
            "LINE: postback reply failed ({}); falling back to push",
            error.text()
        );
        let sent = me
            .call::<IgnoredAny>("_client.push", (&chat, &messages))
            .await;
        if let Err(error) = except(sent)? {
            tracing::error!("LINE: postback push fallback failed: {}", error.text());
            return Ok(());
        }
    }
    if ["READY", "ERROR"].contains(&state.as_str()) {
        me.call::<IgnoredAny>("_cache.mark_delivered", [&number])
            .await?;
        forget().await?;
    }
    Ok(())
}

async fn kind_of(me: &Live<'_>, name: &str) -> Step<Option<String>> {
    me.other(&format!("{HERE}mimetypes.guess_type"))
        .part_of("", [name])
        .await?
        .value(0)
        .await
}

/// Loads the file of a message into the store of the gateway.
async fn keep_file(me: &Live<'_>, id: &Value, kind: &str, name: Option<String>) -> Step<Value> {
    let nothing = || json!({"$tuple": [null, ""]});
    if !is_true(id) || !is_connected(me).await? {
        return Ok(nothing());
    }
    let content = match except(me.part_of("_client.fetch_content", [id]).await)? {
        Ok(content) => content,
        Err(error) => {
            tracing::warn!(
                "LINE: failed to fetch {kind} content for {}: {}",
                str_of(id),
                error.text()
            );
            return Ok(nothing());
        }
    };
    let ending = ending_for(kind).unwrap_or(".bin");
    let work = async {
        let store = async |kind: &str| {
            me.other(&format!("{HERE}cache_{kind}_from_bytes_async"))
                .call_named::<Value>("", [&content], json!({"ext": ending}))
                .await
        };
        let (path, mime) = match kind {
            "image" => (store("image").await?, "image/jpeg".to_owned()),
            "audio" | "video" => {
                let mime = kind_of(me, &format!("{kind}{ending}")).await?;
                let mime = mime.unwrap_or_else(|| format!("{kind}/mp4"));
                (store(kind).await?, mime)
            }
            _ => {
                let name = name.filter(|name| !name.is_empty());
                let name = name.unwrap_or_else(|| format!("line_file{ending}"));
                let mime = kind_of(me, &name).await?;
                let path = me
                    .function(
                        &format!("{HERE}cache_document_from_bytes_async"),
                        (&content, name),
                    )
                    .await?;
                let mime = mime.unwrap_or_else(|| "application/octet-stream".to_owned());
                (path, mime)
            }
        };
        Step::Ok(json!({"$tuple": [path, mime]}))
    };
    Ok(except(work.await)?.unwrap_or_else(|error| {
        tracing::warn!("LINE: failed to cache {kind} payload: {}", error.text());
        nothing()
    }))
}
