//! A message of a person on its way to the agent: whether it is for the bot, its thread, and its files.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Map, Value, json};

use super::{
    HERE, mentions, order,
    words::{as_command, is_only_a_name, quoted, split_quote, thread_of, without_quote},
};
use crate::gateway::{
    apps::{
        text::{ending, text_of},
        things::fields,
    },
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a},
    },
    python::{is_true, str_of, strip, whole_number},
    rules::{HermesError, Rule, live::Live, values::members},
};

const KIND: &str = "gateway.platforms.event:MessageType.";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._voice_may_park",
        |call| {
            let (room, body): (String, String) = (call.get("room_id")?, call.get("body")?);
            let (content, relation): (Value, Value) =
                (call.get("content")?, call.get("relates_to")?);
            let is_claimed: bool = call.get("mention_claimed")?;
            let me = Live::argument(&call, "self");
            async {
                Step::Ok(!is_claimed && can_wait(&me, &room, &body, &content, &relation).await?)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._resolve_message_context",
        |call| {
            let message = Message {
                room: call.get("room_id")?,
                sender: call.get("sender")?,
                id: call.get("event_id")?,
                content: call.get("source_content")?,
                relation: call.get("relates_to")?,
            };
            let (body, is_claimed): (String, bool) =
                (call.get("body")?, call.get("mention_claimed")?);
            let me = Live::argument(&call, "self");
            let gate = me.given_or_none("voice_gate");
            context(&me, &message, body, is_claimed, gate.as_ref())
                .await
                .map(|place| place.map(|place| place.as_tuple()))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._extract_reply_context",
        |call| {
            let (room, body, relation): (String, String, Value) = (
                call.get("room_id")?,
                call.get("body")?,
                call.get("relates_to")?,
            );
            let answer = answer_to(&Live::argument(&call, "self"), &room, body, &relation).await;
            answer.map(|answer| {
                json!({"$tuple": [answer.body, answer.id, answer.text, answer.author, answer.name]})
            })
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._build_inbound_event",
        |call| {
            let message = Message {
                room: call.get("room_id")?,
                sender: call.get("sender")?,
                id: call.get("event_id")?,
                content: call.get("source_content")?,
                relation: call.get("relates_to")?,
            };
            let (body, more): (String, Map<String, Value>) =
                (call.get("body")?, call.get("extra")?);
            let me = Live::argument(&call, "self");
            async {
                let place = match me.given_or_none("ctx") {
                    Some(ctx) => Some(Place::of(&ctx).await?),
                    None => context(&me, &message, body, false, None).await?,
                };
                let Some(place) = place else {
                    return Ok(None);
                };
                Step::Ok(Some(json!(event(&me, &message, place, more).await?.0)))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_text_message",
        |call| {
            let message = Message {
                room: call.get("room_id")?,
                sender: call.get("sender")?,
                id: call.get("event_id")?,
                content: call.get("source_content")?,
                relation: call.get("relates_to")?,
            };
            text(&Live::argument(&call, "self"), &message).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_media_message",
        |call| {
            let message = Message {
                room: call.get("room_id")?,
                sender: call.get("sender")?,
                id: call.get("event_id")?,
                content: call.get("source_content")?,
                relation: call.get("relates_to")?,
            };
            let (kind, is_claimed): (String, bool) =
                (call.get("msgtype")?, call.get("mention_claimed")?);
            file(&Live::argument(&call, "self"), &message, &kind, is_claimed).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._classify_inbound_media",
        |call| {
            let (kind, mime): (String, Value) = (call.get("msgtype")?, call.get("event_mimetype")?);
            let content: Value = call.get("source_content")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            let sort = Sort::of(&kind, &mime, &content);
            let word = any.other(&format!("{KIND}{}", sort.word));
            Step::Ok(json!({"$tuple": [word, sort.mime, sort.is_voice]}))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._download_and_cache_media",
        |call| {
            let (address, id): (String, String) = (call.get("url")?, call.get("event_id")?);
            let (keys, body): (Value, Option<String>) =
                (call.get("encrypted_file")?, call.get("body")?);
            let (mime, is_voice): (String, bool) =
                (call.get("media_type")?, call.get("is_voice_message")?);
            let kind: Value = call.get("msg_type")?;
            let word = kind.get("v")?.as_str()?.to_uppercase();
            let sort = Sort {
                word: ["PHOTO", "VOICE", "AUDIO", "VIDEO"]
                    .into_iter()
                    .find(|known| *known == word)
                    .unwrap_or("DOCUMENT"),
                mime,
                is_voice,
            };
            let keys = (!keys.is_null()).then_some(&keys);
            load(
                &Live::argument(&call, "self"),
                &address,
                &id,
                keys,
                &sort,
                &body.unwrap_or_default(),
            )
            .await
        }
    ),
];

/// A message as Matrix gives it.
struct Message {
    room: String,
    sender: String,
    id: String,
    content: Value,
    relation: Value,
}

/// Where a message belongs. The body is without the name of the bot.
struct Place<'a> {
    body: String,
    is_chat: bool,
    thread: Value,
    name: Value,
    source: Live<'a>,
}

impl<'a> Place<'a> {
    /// The parts of the tuple that `_resolve_message_context` gives in Python.
    async fn of(parts: &Live<'a>) -> Step<Self> {
        let missing = || HermesError::new("builtins:TypeError", "the message has no source");
        Ok(Self {
            body: parts.value(0).await?,
            is_chat: parts.value(1).await?,
            thread: parts.value(3).await?,
            name: parts.value(4).await?,
            source: parts.item(5).await?.ok_or_else(missing)?,
        })
    }

    fn as_tuple(&self) -> Value {
        let kind = if self.is_chat { "dm" } else { "group" };
        json!({"$tuple": [self.body, self.is_chat, kind, self.thread, self.name, self.source]})
    }
}

fn has(list: &Value, room: &str) -> bool {
    members(list).is_some_and(|rooms| rooms.iter().any(|known| known == room))
}

/// Whether the bot takes part in a thread.
async fn is_in_thread(me: &Live<'_>, thread: Option<&Value>) -> Step<bool> {
    match thread.filter(|thread| is_true(thread)) {
        Some(thread) => me.call("_threads.__contains__", [thread]).await,
        None => Ok(false),
    }
}

/// Whether a voice message can wait for the name of the bot. The program Element X sends the name after the voice
/// message, as a message of its own.
async fn can_wait(
    me: &Live<'_>,
    room: &str,
    body: &str,
    content: &Value,
    relation: &Value,
) -> Step<bool> {
    if !is_voice(content) || !me.field::<bool>("_require_mention").await? {
        return Ok(false);
    }
    let lists = fields(me, &["_free_rooms", "_allowed_rooms"]).await?;
    if has(&lists[0], room) || (is_true(&lists[1]) && !has(&lists[1], room)) {
        return Ok(false);
    }
    if is_in_thread(me, thread_of(relation).as_ref()).await? || body.starts_with('/') {
        return Ok(false);
    }
    Ok(!mentions::own_id(me).await?.is_named_in(body, content))
}

/// A person recorded this sound in a Matrix program.
fn has_voice_mark(content: &Value) -> bool {
    !content["org.matrix.msc3245.voice"].is_null()
}

pub(super) fn is_voice(content: &Value) -> bool {
    content["msgtype"] == "m.audio" && has_voice_mark(content)
}

/// Decides whether a message is for the bot. In a room the bot needs its name, if the owner did not choose another way.
/// `gate` is a voice message that can wait for the name.
async fn context<'a>(
    me: &Live<'a>,
    message: &Message,
    body: String,
    is_claimed: bool,
    gate: Option<&Live<'a>>,
) -> Step<Option<Place<'a>>> {
    let Message {
        room,
        sender,
        id,
        content,
        relation,
    } = message;
    let about = me.part_of("_resolve_room_identity", [room]).await?;
    let is_chat: bool = me.call("_is_dm_room", [room]).await?;
    let own = mentions::own_id(me).await?;
    let is_named = is_claimed || own.is_named_in(&body, content);
    let mut thread = thread_of(relation).filter(is_true);
    let rules = fields(
        me,
        &[
            "_allowed_rooms",
            "_free_rooms",
            "_require_mention",
            "_thread_require_mention",
        ],
    )
    .await?;
    let needs_name = is_true(&rules[2]);
    if !is_chat {
        if is_true(&rules[0]) && !has(&rules[0], room) {
            tracing::debug!(
                "Matrix: ignoring message {id} in {room} — room not in MATRIX_ALLOWED_ROOMS whitelist"
            );
            return Ok(None);
        }
        let is_free = has(&rules[1], room);
        let is_in_thread = is_in_thread(me, thread.as_ref()).await?;
        if needs_name && !is_free && !is_in_thread {
            if !is_named && !body.starts_with('/') {
                if let Some(gate) = gate {
                    let args = (room, sender, gate, id, content, relation);
                    me.call::<IgnoredAny>("_parked_voices.park", args).await?;
                }
                tracing::debug!(
                    "Matrix: ignoring message {id} in {room} — no @mention (set MATRIX_REQUIRE_MENTION=false to \
                     disable)"
                );
                return Ok(None);
            }
        } else if is_true(&rules[3]) && is_in_thread && !is_free && !is_named {
            // Two bots in one thread would answer each other without an end.
            tracing::debug!(
                "Matrix: ignoring message {id} in thread {} — no @mention (thread_require_mention=true)",
                text_of(thread.as_ref())
            );
            return Ok(None);
        }
    }
    let body = if is_named && needs_name {
        without_name(&own, &body, relation)
    } else {
        body
    };
    if thread.is_none() && starts_thread(me, is_chat, is_named).await? {
        thread = Some(id.as_str().into());
    }
    if let Some(gate) = gate {
        me.call::<IgnoredAny>("_parked_voices.release", (room, sender, gate))
            .await?;
    }
    let name: Value = me.call("_get_display_name", (room, sender)).await?;
    let kind = if is_chat { "dm" } else { "group" };
    let known = fields(
        &about,
        &[
            "display_name",
            "room_topic",
            "server_name",
            "joined_member_count",
        ],
    )
    .await?;
    let named = json!({
        "chat_id": room, "chat_name": known[0], "chat_type": kind, "user_id": sender, "user_name": name,
        "thread_id": thread, "chat_topic": known[1], "guild_id": known[2],
        "parent_chat_id": thread.as_ref().map(|_| room), "message_id": id,
        "is_bot": content["msgtype"] == "m.notice",
    });
    let source = me.part_of_named("build_source", (), named).await?;
    // Two people have a chat of their own. With more people, or when nobody knows how many, the chat is shared.
    let is_shared = is_chat && known[3].as_i64().is_none_or(|count| count > 2);
    source.set("shared_session", is_shared).await?;
    if let Some(thread) = &thread {
        me.call::<IgnoredAny>("_threads.mark_async", [thread])
            .await?;
    }
    me.call::<IgnoredAny>("_background_read_receipt", (room, id))
        .await?;
    Ok(Some(Place {
        body,
        is_chat,
        thread: thread.into(),
        name,
        source,
    }))
}

/// The text without the name of the bot.
fn without_name(own: &mentions::Own, body: &str, relation: &Value) -> String {
    if relation.get("m.in_reply_to").is_some_and(is_true) {
        // The quote names the author of the first message, and that can be the bot.
        let (quote, answer) = split_quote(body);
        format!("{quote}{}", own.without_name(answer))
    } else {
        own.without_name(body)
    }
}

/// Whether the answer to a message starts a new thread.
async fn starts_thread(me: &Live<'_>, is_chat: bool, is_named: bool) -> Step<bool> {
    let names = if is_chat {
        ["_dm_mention_threads", "_dm_auto_thread"]
    } else {
        ["_matrix_session_scope", "_auto_thread"]
    };
    let rules = fields(me, &names).await?;
    Ok(if is_chat {
        (is_true(&rules[0]) && is_named) || is_true(&rules[1])
    } else {
        rules[0] == "thread" || (rules[0] != "room" && is_true(&rules[1]))
    })
}

/// The message that a message answers.
struct Answered {
    body: String,
    id: Value,
    text: Option<String>,
    author: Option<String>,
    name: Value,
}

async fn answer_to(me: &Live<'_>, room: &str, body: String, relation: &Value) -> Step<Answered> {
    let id = relation["m.in_reply_to"]["event_id"].clone();
    let mut answer = Answered {
        body,
        id,
        text: None,
        author: None,
        name: Value::Null,
    };
    if is_true(&answer.id) && answer.body.starts_with("> ") {
        (answer.text, answer.author) = quoted(&answer.body);
        answer.body = without_quote(&answer.body);
        if let Some(author) = answer.author.as_ref().filter(|author| !author.is_empty()) {
            answer.name = me.call("_get_display_name", (room, author)).await?;
        }
    }
    Ok(answer)
}

/// The event for the gateway, and whether it is a command.
async fn event<'a>(
    me: &Live<'a>,
    message: &Message,
    place: Place<'a>,
    mut more: Map<String, Value>,
) -> Step<(Live<'a>, bool)> {
    let answer = answer_to(me, &message.room, place.body, &message.relation).await?;
    let mut body = answer.body;
    let mut is_command = false;
    match more
        .remove("media_msgtype")
        .filter(|kind| !kind.is_null())
        .as_ref()
        .and_then(Value::as_str)
    {
        None => {
            // The quote before a command is gone now.
            body = as_command(me, body).await?;
            is_command = body.starts_with('/');
            let word = if is_command { "COMMAND" } else { "TEXT" };
            more.insert(
                "message_type".to_owned(),
                json!(me.other(&format!("{KIND}{word}"))),
            );
        }
        Some(kind) => {
            if is_only_a_name(me, kind, &body.as_str().into()).await? {
                body = String::new();
            }
        }
    }
    let named = [
        ("text", body.into()),
        ("source", json!(place.source)),
        ("raw_message", json!(me.given("source_content"))),
        ("message_id", message.id.as_str().into()),
        ("reply_to_message_id", answer.id),
        ("reply_to_text", answer.text.into()),
        ("reply_to_author_id", answer.author.into()),
        ("reply_to_author_name", answer.name),
        ("user_id", message.sender.as_str().into()),
        ("user_name", place.name),
    ];
    more.extend(named.map(|(name, value)| (name.to_owned(), value)));
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), more.into())
        .await?;
    Ok((event, is_command))
}

/// A message with a text.
async fn text(me: &Live<'_>, message: &Message) -> Step<()> {
    let body = text_of(message.content.get("body"));
    if body.is_empty() || wakes_a_voice(me, message, &body).await? {
        return Ok(());
    }
    order::is_clear(&message.id);
    let body = as_command(me, body).await?;
    let Some(place) = context(me, message, body, false, None).await? else {
        return Ok(());
    };
    let (event, is_command) = event(me, message, place, Map::new()).await?;
    let is_joined = !is_command && me.field::<f64>("_text_batch_delay_seconds").await? > 0.0;
    let method = if is_joined {
        "_enqueue_text_event"
    } else {
        "handle_message"
    };
    me.call::<IgnoredAny>(method, [event]).await.map(|_| ())
}

/// Whether a message is only the name of the bot for a voice message that waits. Then the voice message goes on.
async fn wakes_a_voice(me: &Live<'_>, message: &Message, body: &str) -> Step<bool> {
    let (room, sender) = (&message.room, &message.sender);
    let has_voice = async || {
        me.call::<bool>("_parked_voices.pending", (room, sender))
            .await
    };
    let is_late = order::has_earlier(&message.id);
    if !is_late && !has_voice().await? {
        return Ok(false);
    }
    let own = mentions::own_id(me).await?;
    if !strip(&own.without_name(body)).is_empty() || !own.is_named_in(body, &message.content) {
        return Ok(false);
    }
    if is_late {
        order::earlier_ones(&message.id).await;
        if !has_voice().await? {
            return Ok(false);
        }
    }
    // A voice message that comes after this one is not meant.
    let limit: Value = me.call("_parked_voices.mark", ()).await?;
    order::is_clear(&message.id);
    me.call::<IgnoredAny>("_parked_voices.settle", (room, sender))
        .await?;
    let named = json!({"before": limit});
    let voice = me
        .make_named("_parked_voices.claim", (room, sender), named)
        .await?;
    let Some(voice) = voice else {
        return Ok(false);
    };
    let args = (
        room,
        sender,
        voice.item(0).await?,
        me.given("event_ts"),
        voice.item(1).await?,
        voice.item(2).await?,
        "m.audio",
    );
    me.call_named::<IgnoredAny>(
        "_handle_media_message",
        args,
        json!({"mention_claimed": true}),
    )
    .await?;
    me.call::<IgnoredAny>("_background_read_receipt", (room, &message.id))
        .await?;
    Ok(true)
}

/// What kind of file a message has.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Sort {
    word: &'static str,
    mime: String,
    is_voice: bool,
}

impl Sort {
    fn of(kind: &str, mime: &Value, content: &Value) -> Self {
        let is_voice = kind == "m.audio" && has_voice_mark(content);
        let (word, usual) = match kind {
            "m.image" => ("PHOTO", "image/png"),
            "m.audio" if is_voice => ("VOICE", "audio/ogg"),
            "m.audio" => ("AUDIO", "audio/ogg"),
            "m.video" => ("VIDEO", "video/mp4"),
            _ => ("DOCUMENT", "application/octet-stream"),
        };
        let mime = if is_true(mime) {
            str_of(mime)
        } else {
            usual.to_owned()
        };
        Self {
            word,
            mime,
            is_voice,
        }
    }
}

/// A message with a file. The bot loads the file only when the message is for it.
async fn file(me: &Live<'_>, message: &Message, kind: &str, is_claimed: bool) -> Step<()> {
    let Message {
        room,
        sender,
        id,
        content,
        relation,
    } = message;
    let body = text_of(content.get("body"));
    let mut address = text_of(content.get("url"));
    if !address.is_empty() && !address.starts_with("mxc://") {
        tracing::warn!("[Matrix] Rejecting inbound media {id} with non-MXC URL");
        return Ok(());
    }
    let info = &content["info"];
    let size = whole_number(&info["size"]).unwrap_or_default();
    let most: i64 = me.field("_max_media_bytes").await?;
    if size > most {
        tracing::warn!("[Matrix] Rejecting oversized inbound media {id} ({size} > {most} bytes)");
        return Ok(());
    }
    // An encrypted file has its address together with its key.
    let keys = content.get("file").filter(|keys| dict(keys).is_some());
    if address.is_empty() {
        address = keys.map_or_default(|keys| text_of(keys.get("url")));
        if !address.is_empty() && !address.starts_with("mxc://") {
            tracing::warn!("[Matrix] Rejecting inbound encrypted media {id} with non-MXC URL");
            return Ok(());
        }
    }
    let keys = keys.filter(|keys| keys.get("url").is_some_and(is_true));
    let sort = Sort::of(kind, &info["mimetype"], content);
    let gate = if !is_claimed && can_wait(me, room, &body, content, relation).await? {
        order::earlier_ones(id).await;
        Some(me.part_of("_parked_voices.begin", (room, sender)).await?)
    } else {
        None
    };
    order::is_clear(id);
    let place = context(me, message, body.clone(), is_claimed, gate.as_ref()).await;
    if let Some(gate) = &gate {
        me.call::<IgnoredAny>("_parked_voices.release", (room, sender, gate))
            .await?;
    }
    let Some(place) = place? else {
        return Ok(());
    };
    let mut path = None;
    if !address.is_empty() {
        let args = json!([
            address,
            id,
            keys,
            me.other(&format!("{KIND}{}", sort.word)),
            sort.mime,
            sort.is_voice,
            body
        ]);
        let loaded = me
            .call::<Option<String>>("_download_and_cache_media", args)
            .await;
        match except(loaded)? {
            Ok(loaded) => path = loaded.filter(|path| !path.is_empty()),
            Err(error) if is_a(me, &error, &[&format!("{HERE}MatrixMediaTooLarge")]).await? => {
                tracing::warn!(
                    "[Matrix] Rejecting oversized inbound media {id}: {}",
                    error.text()
                );
                return Ok(());
            }
            Err(error) => tracing::warn!("[Matrix] Failed to cache media: {}", error.text()),
        }
        if path.is_none() && keys.is_none() {
            let far: String = me.call("_mxc_to_http", [&address]).await?;
            path = Some(far).filter(|far| !far.is_empty());
        }
    }
    let kinds = path.as_ref().map(|_| [&sort.mime]);
    let more = json!({
        "message_type": me.other(&format!("{KIND}{}", sort.word)),
        "media_urls": path.as_ref().map(|path| [path]),
        "media_types": kinds,
        "media_msgtype": kind,
    });
    let more = dict(&more).cloned().unwrap_or_default();
    let (event, _) = event(me, message, place, more).await?;
    me.call::<IgnoredAny>("handle_message", [event])
        .await
        .map(|_| ())
}

/// Loads a file and writes it to the store of the gateway. `keys` are for an encrypted file.
async fn load(
    me: &Live<'_>,
    address: &str,
    id: &str,
    keys: Option<&Value>,
    sort: &Sort,
    body: &str,
) -> Step<Option<String>> {
    const STORE: &str = "gateway.platforms.base:";
    let args = (
        me.given("self._client"),
        address,
        me.given("self._max_media_bytes"),
    );
    let mut content = me
        .other(&format!("{HERE}download_mxc_capped"))
        .part_of("", args)
        .await?;
    if let Some(keys) = keys {
        let key = match &keys["key"] {
            Value::Object(key) => key.get("k").unwrap_or(&Value::Null),
            key => key,
        };
        let parts = [key, &keys["hashes"]["sha256"], &keys["iv"]];
        if !parts.iter().all(|part| is_true(part)) {
            tracing::warn!("[Matrix] Encrypted media event missing decryption metadata for {id}");
            return Ok(None);
        }
        content = me
            .other("mautrix.crypto.attachments:decrypt_attachment")
            .part_of("", (&content, parts[0], parts[1], parts[2]))
            .await?;
    }
    let save = async |function: &str, ending: &str| {
        me.other(&format!("{STORE}{function}"))
            .call_named::<String>("", [&content], json!({"ext": ending}))
            .await
            .map(Some)
    };
    match sort.word {
        "PHOTO" => {
            let ending = match sort.mime.as_str() {
                "image/png" => ".png",
                "image/gif" => ".gif",
                "image/webp" => ".webp",
                _ => ".jpg",
            };
            let path = save("cache_image_from_bytes_async", ending).await?;
            tracing::info!(
                "[Matrix] Cached user image at {}",
                path.as_deref().unwrap_or_default()
            );
            Ok(path)
        }
        "AUDIO" | "VOICE" => {
            let ending = match ending(body) {
                "" => ".ogg",
                ending => ending,
            };
            save("cache_audio_from_bytes_async", ending).await
        }
        word => {
            let name = match body {
                "" if word == "VIDEO" => "video.mp4",
                "" => "document",
                name => name,
            };
            me.function(
                &format!("{STORE}cache_document_from_bytes_async"),
                (&content, name),
            )
            .await
            .map(Some)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Sort, has, is_voice};

    #[test]
    fn a_recorded_sound_is_a_voice_message() {
        let voice = json!({"msgtype": "m.audio", "org.matrix.msc3245.voice": {}});
        assert!(is_voice(&voice));
        assert!(!is_voice(&json!({"msgtype": "m.audio"})));
        let sort = Sort::of("m.audio", &json!(""), &voice);
        assert_eq!(
            (sort.word, sort.mime.as_str(), sort.is_voice),
            ("VOICE", "audio/ogg", true)
        );
        let sort = Sort::of("m.file", &json!("text/plain"), &json!({}));
        assert_eq!((sort.word, sort.mime.as_str()), ("DOCUMENT", "text/plain"));
    }

    #[test]
    fn a_list_of_rooms_is_a_set() {
        assert!(has(&json!({"$set": ["!a:b"]}), "!a:b"));
        assert!(!has(&json!({"$set": []}), "!a:b"));
        assert!(!has(&json!(null), "!a:b"));
    }
}
