//! The text that the model gets for a message: who wrote it, what the files are, and which message it answers. It is a
//! part of `gateway/run_inbound.py` of Hermes.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{
    adapters::{Gateway, text},
    ask::{Done, must},
    dictionary::field,
    event::clean_name,
    steps::member,
};
use crate::gateway::{
    python::pattern,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, to_text},
    },
};

/// What Python does not take for a part of a word, a dot, a line or a space.
static ODD: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}_.\- ]"));

const UNKNOWN_TYPE: &str = "application/octet-stream";
const NO_NAME: &str = "gateway.run_inbound:_UNKNOWN_ATTACHMENT_NAME";
/// The start of the name of a file that a relay loaded. The rest of the name is random.
const FROM_RELAY: &str = "relay_media_";
const TEXT_ENDINGS: [&str; 11] = [
    ".txt", ".md", ".csv", ".log", ".json", ".xml", ".yaml", ".yml", ".toml", ".ini", ".cfg",
];
const SOUND_NOTE: [&str; 4] = [
    "an audio file attachment",
    "audio",
    "transcribe or process",
    "a transcription or media tool",
];
const VIDEO_NOTE: [&str; 4] = [
    "a video attachment",
    "video",
    "inspect or process",
    "a video analysis or media tool",
];

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.run_inbound:discord_triggering_note", &[], |call| {
        Some(discord_note(&to_text(&call.get("message_id")?)?).into())
    }),
    function!(
        "gateway.run_inbound:strip_discord_triggering_note",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let given: Value = call.get("message_text")?;
            without_discord_note(&event, &given)
                .await
                .map(|rest| rest.map_or_else(|| json!(event.given("message_text")), Value::from))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prefix_inbound_sender_context",
        &[],
        |call| {
            let gateway = Gateway::of(&call);
            with_sender(&gateway, call.get("message_text")?).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._classify_inbound_media",
        &[],
        |call| {
            let Truth(is_heard) = call.get("pending_stt_prepared")?;
            sort_files(&Live::argument(&call, "event"), is_heard).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._inbound_attachment_display_name",
        &[],
        |call| {
            let near = Live::name(&call, NO_NAME);
            let path: String = call.get("path")?;
            let name: Value = call.get("original_name")?;
            let names = names_of_file(&near, &path, &name).await;
            names.map(|items| json!(Tuple { items }))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._inbound_original_names",
        &[],
        |call| names_of_files(&Live::argument(&call, "event")).await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepend_inbound_media_file_notes",
        &[],
        |call| {
            let near = Live::name(&call, NO_NAME);
            let names: Value = call.get("original_names")?;
            let sounds: Vec<String> = call.get("audio_file_paths")?;
            let videos: Vec<String> = call.get("video_paths")?;
            let files = [(SOUND_NOTE, sounds), (VIDEO_NOTE, videos)];
            with_file_notes(&near, call.get("message_text")?, files, &names).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepend_inbound_document_notes",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            with_document_notes(&event, call.get("message_text")?).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepend_inbound_reply_context",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let source = Live::optional(&call, "source");
            with_reply(&event, source.as_ref(), call.get("message_text")?).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepare_inbound_message_text",
        &[],
        |call| prepare(&Gateway::of(&call), &call.get("session_key")?).await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepare_profile_scoped_inbound_message_text",
        &[],
        |call| prepare_for_profile(&Gateway::of(&call)).await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._expand_inbound_context_references",
        &[],
        |call| add_references(&Gateway::of(&call)).await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prepare_clarify_reply_text",
        &[],
        |call| words_of_answer(&Gateway::of(&call)).await
    ),
];

/// The value of `getattr(object, name, other)`.
pub(super) async fn attribute(
    near: &Live<'_>,
    object: Option<&Live<'_>>,
    name: &str,
    other: bool,
) -> Done<Value> {
    let args = (object, name, other);
    near.function("builtins:getattr", args).await
}

/// The things of a list in the message. A test can have a message without the list.
async fn list(event: &Live<'_>, name: &str) -> Done<Vec<Value>> {
    let list: Option<Value> = event.known_field(name).await?;
    Ok(match list {
        Some(Value::Array(list)) => list,
        _ => Vec::new(),
    })
}

fn wrong_type(value: &Value, method: &str) -> HermesError {
    let class = crate::gateway::python::class_name(value);
    let text = format!("'{class}' object has no attribute '{method}'");
    HermesError::new("builtins:AttributeError", text)
}

fn discord_note(id: &str) -> String {
    format!(
        "[Triggering message id: `{id}` — use as `message_id` for reply/react/pin via the discord tools.]"
    )
}

/// The text without the note for Discord. `None` is a text that stays as it is.
pub(super) async fn without_discord_note(event: &Live<'_>, given: &Value) -> Done<Option<String>> {
    let id: Value = event.known_field("message_id").await?.unwrap_or_default();
    let Some(given) = given.as_str().filter(|_| is_true(&id)) else {
        return Ok(None);
    };
    let note = discord_note(&text(event, &id).await?);
    let rest = given.strip_prefix(&note);
    Ok(rest
        .and_then(|rest| rest.strip_prefix("\n\n"))
        .map(str::to_owned))
}

/// In a chat of several people the model must know who writes.
async fn with_sender(gateway: &Gateway<'_>, message: String) -> Done<String> {
    let settings = gateway.this.child("config").await?;
    let setting = |name, other| attribute(&gateway.this, settings.as_ref(), name, other);
    let named = json!({
        "group_sessions_per_user": setting("group_sessions_per_user", true).await?,
        "thread_sessions_per_user": setting("thread_sessions_per_user", false).await?,
    });
    let label = gateway.name("gateway.run_inbound:label_shared_sender");
    let source = Live::argument(gateway.call, "source");
    let message: String = label.call_named("", (source, message), named).await?;
    let event = Live::argument(gateway.call, "event");
    let context: Value = event
        .known_field("channel_context")
        .await?
        .unwrap_or_default();
    if !is_true(&context) {
        return Ok(message);
    }
    let context = text(&event, &context).await?;
    Ok(format!("{context}\n\n[New message]\n{message}"))
}

/// The type of a file, or an empty text.
fn type_of(types: &[Value], index: usize) -> Done<&str> {
    types.get(index).map_or(Ok(""), |kind| {
        kind.as_str().ok_or_else(|| wrong_type(kind, "startswith"))
    })
}

async fn is_kind(event: &Live<'_>, kind: &str, index: usize) -> Done<bool> {
    let ask = format!("gateway.run:_event_media_is_{kind}");
    let Truth(is_so) = event.function(&ask, (event, index)).await?;
    Ok(is_so)
}

/// Sorts the files into images, speech, other sound and videos. The type of a file counts more than the type of the
/// message, because a message can have several files.
async fn sort_files(event: &Live<'_>, is_heard: bool) -> Done<Value> {
    let [mut images, mut speech, mut sounds, mut videos] = [const { Vec::new() }; 4];
    let files = list(event, "media_urls").await?;
    if files.is_empty() {
        let items = (images, speech, sounds, videos);
        return Ok(json!(Tuple::<(
            Vec<Value>,
            Vec<Value>,
            Vec<Value>,
            Vec<Value>
        )> {
            items
        }));
    }
    let types: Vec<Value> = event.field("media_types").await?;
    let message = member(event, "message_type").await?;
    for (index, file) in files.into_iter().enumerate() {
        let kind = type_of(&types, index)?;
        if is_kind(event, "image", index).await? {
            images.push(file.clone());
        }
        if is_kind(event, "audio", index).await? {
            if ["audio", "document"].contains(&message.as_str()) {
                sounds.push(file.clone());
            } else if !is_heard && is_kind(event, "stt_input", index).await? {
                speech.push(file.clone());
            }
        }
        if kind.starts_with("video/") || (kind.is_empty() && message == "video") {
            videos.push(file);
        }
    }
    let items = (images, speech, sounds, videos);
    Ok(json!(Tuple { items }))
}

/// The last part of a path.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// The ending of a file in small letters, such as `.txt`. A dot at the start of a name begins no ending.
fn ending(path: &str) -> String {
    let name = file_name(path).trim_start_matches('.');
    let ending = name.rfind('.').map_or("", |dot| &name[dot..]);
    ending.to_lowercase()
}

/// The name that the person gave the file, and the path for the agent. The agent cannot see each file.
async fn names_of_file(
    near: &Live<'_>,
    path: &str,
    original: &Value,
) -> Done<(String, Option<String>)> {
    let find = near.other("terminal_backends.credential_files:to_agent_visible_cache_path");
    let named = json!({"host_spill": path.starts_with('/')});
    let visible = find.call_named("", [path], named).await?;
    let stored = file_name(path);
    let name = clean_name(original.as_str().unwrap_or_default());
    if name.is_empty() && stored.starts_with(FROM_RELAY) {
        return Ok((near.other(NO_NAME).field("").await?, visible));
    }
    let name = if name.is_empty() {
        // Hermes stores a file as `kind_random_name`.
        stored.splitn(3, '_').nth(2).unwrap_or(stored)
    } else {
        &name
    };
    Ok((ODD.replace_all(name, "_").into_owned(), visible))
}

async fn names_of_files(event: &Live<'_>) -> Done<Value> {
    let names = list(event, "media_filenames").await?;
    let files = list(event, "media_urls").await?;
    let rows = files.into_iter().zip(names);
    let rows = rows.filter(|(_, name)| is_true(name));
    Ok(rows
        .filter_map(|(file, name)| Some((file.as_str()?.to_owned(), name)))
        .collect::<Map<_, _>>()
        .into())
}

/// A note with the path of each sound and each video, because the model does not get their content.
async fn with_file_notes(
    near: &Live<'_>,
    mut message: String,
    files: [([&str; 4], Vec<String>); 2],
    names: &Value,
) -> Done<String> {
    for ([what, noun, verb, tool], paths) in files {
        for path in paths {
            let original = field(names, &path).cloned().unwrap_or_default();
            let (name, visible) = names_of_file(near, &path, &original).await?;
            let note = visible.map_or_else(
                || {
                    format!(
                        "[The user sent {what}: '{name}'. File unavailable in this sandbox.]"
                    )
                },
                |path| {
                    format!(
                        "[The user sent {what}: '{name}'. It is saved at: {path}. Its content is not inlined here. If \
                         the user's request involves what the {noun} contains, {verb} it yourself — for example by \
                         passing the path to {tool} — instead of asking the user to describe it. Only ask what to do \
                         with it if their intent is genuinely unclear.]"
                    )
                },
            );
            message = format!("{note}\n\n{message}");
        }
    }
    Ok(message)
}

/// A note for each other file. The model must know that it is there.
async fn with_document_notes(event: &Live<'_>, mut message: String) -> Done<String> {
    let files = list(event, "media_urls").await?;
    if files.is_empty() {
        return Ok(message);
    }
    let in_text = list(event, "media_text_inlined").await?;
    let originals = list(event, "media_filenames").await?;
    let types: Vec<Value> = event.field("media_types").await?;
    for (index, file) in files.iter().enumerate() {
        if is_kind(event, "image", index).await?
            || is_kind(event, "audio", index).await?
            || is_kind(event, "video", index).await?
        {
            continue;
        }
        let path = text(event, file).await?;
        let mut kind = types.get(index).cloned().unwrap_or_else(|| "".into());
        if kind == "" || kind == UNKNOWN_TYPE {
            kind = if TEXT_ENDINGS.contains(&ending(&path).as_str()) {
                "text/plain".into()
            } else {
                let guess = event.made_by("mimetypes:guess_type", [&path]).await?;
                let guess: Value = must(guess)?.value(0).await?;
                if is_true(&guess) {
                    guess
                } else {
                    UNKNOWN_TYPE.into()
                }
            };
        }
        let original = originals.get(index).cloned().unwrap_or_default();
        let (name, visible) = names_of_file(event, &path, &original).await?;
        // Only a bot that put the content in the text says so.
        let is_in_text = in_text.get(index) == Some(&Value::Bool(true));
        let write = event.other("gateway.run:_build_document_context_note");
        let named = json!({"content_inlined": is_in_text});
        let note: String = write.call_named("", (name, visible, kind), named).await?;
        message = format!("{note}\n\n{message}");
    }
    Ok(message)
}

/// Puts the message that the person answers before the text. In Discord the id of the message comes first of all, so
/// that [`without_discord_note`] can take it away for the saved conversation.
async fn with_reply(
    event: &Live<'_>,
    source: Option<&Live<'_>>,
    mut message: String,
) -> Done<String> {
    let quote: Value = event
        .known_field("reply_to_text")
        .await?
        .unwrap_or_default();
    let mut answered = Value::Null;
    if is_true(&quote) {
        answered = event.field("reply_to_message_id").await?;
    }
    if is_true(&answered) {
        let source = source.ok_or_else(|| wrong_type(&Value::Null, "platform"))?;
        let items = (
            source.child("platform").await?,
            source.field::<Value>("chat_id").await?,
            answered,
        );
        let Truth(is_own) = event
            .known_field("reply_to_is_own_message")
            .await?
            .unwrap_or_default();
        let named = json!({"own_message": is_own, "replied_to": Tuple { items }});
        let point = event.other("gateway.run_inbound:reply_pointer");
        let quote = text(event, &quote).await?;
        let note: String = point.call_named("", [quote], named).await?;
        message = format!("{note}\n\n{message}");
    }
    let Some(source) = source else {
        return Ok(message);
    };
    let id: Value = event.known_field("message_id").await?.unwrap_or_default();
    if member(source, "platform").await? == "discord" && is_true(&id) {
        let Truth(has_tools) = event
            .function("gateway.session:_discord_tools_loaded", ())
            .await?;
        if has_tools {
            let note = discord_note(&text(event, &id).await?);
            message = format!("{note}\n\n{message}");
        }
    }
    Ok(message)
}

/// The whole text of a turn. `None` means that the message was refused, and the person knows it.
async fn prepare(gateway: &Gateway<'_>, key: &Value) -> Done<Value> {
    let this = &gateway.this;
    let event = Live::argument(gateway.call, "event");
    let source = Live::argument(gateway.call, "source");
    let shared = |name| gateway.name(&format!("gateway.run_inbound:{name}"));
    // The files must be in the folders of the profile before anything reads them.
    shared("rehome_inbound_media")
        .call::<Value>("", [&event])
        .await?;
    let speech = "_gateway_pending_stt_text";
    let is_heard: bool = event.function("builtins:hasattr", (&event, speech)).await?;
    let written = event.field(if is_heard { speech } else { "text" }).await?;
    let written = Some(written).filter(is_true).unwrap_or_else(|| "".into());
    let mut key = key.clone();
    if !is_true(&key) {
        key = this.call("_session_key_for_source", [&source]).await?;
    }
    this.call::<Value>("_consume_pending_native_image_paths", [&key])
        .await?;
    shared("consume_native_media")
        .call::<Value>("", (this, &key))
        .await?;
    // References count only in the words of the person, so this comes before all notes.
    let find = "gateway.session_context_refs:authored_reference_context";
    let args = (this, &event, &source, &key, written);
    let Some(rendered) = event.made_by(find, args).await? else {
        return Ok(Value::Null);
    };
    let (message, attached): (Value, String) = (rendered.value(0).await?, rendered.value(1).await?);
    let args = (&event, &source, message);
    let mut message: Value = this.call("_prefix_inbound_sender_context", args).await?;
    let files = this.part_of("_classify_inbound_media", (&event, is_heard));
    let files = files.await?;
    let images: Value = files.value(0).await?;
    if is_true(&images) {
        let args = (&source, &key, &message, &images);
        let more: Value = this.call("_enrich_inbound_images", args).await?;
        let args = (&event, message, more, images);
        message = shared("record_vision_note").call("", args).await?;
    }
    let speech: Value = files.value(1).await?;
    if is_true(&speech) {
        let args = (&event, &source, message, speech);
        message = this.call("_enrich_inbound_voice", args).await?;
    }
    let args = (&source, &key, files.item(2).await?, files.item(3).await?);
    let files = this.part_of("_route_inbound_native_media", args).await?;
    let names: Value = this.call("_inbound_original_names", [&event]).await?;
    let args = (message, files.item(0).await?, files.item(1).await?, names);
    let message: Value = this.call("_prepend_inbound_media_file_notes", args).await?;
    let args = (&event, message);
    let message: String = this.call("_prepend_inbound_document_notes", args).await?;
    let args = (&event, &source, format!("{message}{attached}"));
    this.call("_prepend_inbound_reply_context", args).await
}

/// The same with the settings of the profile that answers.
async fn prepare_for_profile(gateway: &Gateway<'_>) -> Done<Value> {
    let this = &gateway.this;
    let given = |name| Object::argument(name);
    let named = json!({
        "event": given("event"), "source": given("source"), "history": given("history"),
        "session_key": given("session_key"),
    });
    let work = this.call_named("_prepare_inbound_message_text", (), named);
    if !gateway.has_profiles().await? {
        return work.await;
    }
    let find = this.make("_resolve_profile_home_for_source", [given("source")]);
    let home = find.await?;
    let scope = gateway.name("gateway.run:_async_profile_runtime_scope");
    scope.within("", [home], work).await
}

/// Adds the content behind each `@` reference. `None` means that Hermes refused it and told the person.
async fn add_references(gateway: &Gateway<'_>) -> Done<Value> {
    let source = Live::argument(gateway.call, "source");
    let args = (
        &gateway.this,
        &source,
        Object::argument("session_key"),
        Object::argument("message_text"),
    );
    let find = gateway.name("gateway.session_context_refs:inbound_references");
    let found = find.part_of("", args).await?;
    let refusal: Value = found.value(1).await?;
    if refusal.is_null() {
        return found.value(0).await;
    }
    let may_tell = gateway.name("gateway.bot_peer_notices:automatic_notices_allowed");
    let Truth(may_tell) = may_tell.call("", [&source]).await?;
    if may_tell {
        let bot = gateway
            .this
            .make("_delivery_adapter_for", [&source])
            .await?;
        if let Some(bot) = bot {
            let chat: Value = source.field("chat_id").await?;
            bot.make("send", (chat, refusal)).await?;
        }
    }
    Ok(Value::Null)
}

/// The answer to a question of the agent, written or spoken. An answer to a voice message has only the written words.
async fn words_of_answer(gateway: &Gateway<'_>) -> Done<Value> {
    let event = Live::argument(gateway.call, "event");
    let typed = "_telegram_replied_voice_typed_text";
    let typed: Value = event.known_field(typed).await?.unwrap_or_default();
    if is_true(&typed) {
        return Ok(typed);
    }
    let find = gateway.this.call("_pending_event_audio_paths", [&event]);
    let Truth(has_speech) = find.await?;
    let strip = crate::gateway::python::strip;
    if !has_speech {
        let text: Option<String> = event.field("text").await?;
        return Ok(strip(&text.unwrap_or_default()).into());
    }
    let hear = "_transcribe_pending_audio_event_once";
    let heard = gateway.this.part_of(hear, (&event, "")).await?;
    let heard: Vec<String> = heard.value(1).await?;
    let heard: Vec<_> = heard.iter().map(|words| strip(words)).collect();
    let heard: Vec<_> = heard
        .into_iter()
        .filter(|words| !words.is_empty())
        .collect();
    Ok(heard.join("\n\n").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_only_safe_letters() {
        assert_eq!(ODD.replace_all("a b²é[1]\u{301}.txt", "_"), "a b²é_1__.txt");
        assert_eq!(ending("/a.b/c.TXT"), ".txt");
        assert_eq!(ending("/a.b/.profile"), "");
        assert_eq!(ending("a."), ".");
    }
}
