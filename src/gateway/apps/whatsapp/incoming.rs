//! A message that comes from the bridge to WhatsApp, until the gateway takes it.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::gate::{bare_id, is_answer_to_bot, without_bot};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::{
        documents::{self, Content, MOST_BYTES},
        kit::{is_set, say, say_now, text_of, word_of},
    },
    commands::step::{Step, except},
    files::resolve,
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Object, Tuple, is_true, is_word, members},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)*| $work:expr) => {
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
    Rule::plain(
        "plugins.platforms.whatsapp.adapter:_is_allowed_bridge_path",
        &[":_cache_dirs()"],
        |call| {
            let folders: Tuple<Vec<Value>> = call.need(":_cache_dirs()")?;
            let path: String = call.get("url")?;
            if path.contains('\0') {
                return Some(false.into());
            }
            let folders: Option<Vec<_>> = folders.items.iter().map(folder).collect();
            // A link could lead out of the folder, so this looks at the real places.
            let path = resolve(&std::path::absolute(path).ok()?);
            let is_inside = folders?
                .iter()
                .any(|folder| path.starts_with(resolve(folder)));
            Some(is_inside.into())
        },
    ),
    app!("_process_inbound", |bot| take(bot)),
    app!("_may_transcribe_at_gate", |bot, data: Dict| {
        may_listen(bot, &data.0)
    }),
    plain!(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter._classify_bridge_message",
        &[],
        |call, data: Dict| Kind::of(&data.0).object()
    ),
    app!(
        "_collect_bridge_media",
        |bot, data: Dict, msg_type: Value| async {
            let files = files(bot, &data.0, Kind::from(&msg_type).ok_or_else(for_python)?).await?;
            let items: (Vec<_>, Vec<_>) = files.into_iter().unzip();
            Ok(Tuple { items })
        }
    ),
    app!(
        "_inject_document_text",
        |bot, cached_urls: Vec<String>, body: Option<String>, own: Option<usize>| async {
            let own = own.unwrap_or(cached_urls.len());
            let text = body.unwrap_or_default();
            let items = with_documents(bot, &cached_urls, text, own).await?;
            Ok(Tuple { items })
        }
    ),
    app!(
        "_quoted_media",
        |bot, data: Dict, raw_reply_id: Value| async {
            let files = quoted_files(bot, &data.0, &raw_reply_id).await?;
            let files = files.into_iter().map(|items| Tuple { items });
            Ok(files.collect::<Vec<_>>())
        }
    ),
    app!("_spoken_mention_clips", |bot, data: Dict| async {
        Ok(match spoken_name(bot, &data.0).await? {
            Some(clips) => json!(clips),
            None => json!([]),
        })
    }),
    app!("_build_message_event", |bot, data: Dict| async {
        match except(event(bot, &data.0).await)? {
            Ok(event) => Ok(event),
            Err(error) if error.is("ferrmes:for_python") => Err(error),
            Err(error) => {
                let name: String = bot.field("name").await?;
                say(
                    bot,
                    &format!("[{name}] Error building event: {}", error.text()),
                )
                .await?;
                Ok(Value::Null)
            }
        }
    }),
];

const DATA: &str = "data";
const VOICE_PLACE: &str = "[ptt received]";
/// The start of a text that the owner wrote with the number of the bot.
const BY_OWNER: &str = "[owner reply] ";
/// The words of such a message come from a card or a map, and not from the person who sent it.
const FROM_OTHERS: &[&str] = &["contact", "contacts", "location", "live_location"];
const UNKNOWN_FILE: &str = "application/octet-stream";

fn folder(path: &Value) -> Option<std::path::PathBuf> {
    let path = path.get("$path").unwrap_or(path).as_str()?;
    Some(path.into())
}

/// The kinds of messages that the bridge gives to the gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Location,
    Photo,
    Video,
    Audio,
    Voice,
    Document,
    Sticker,
}

impl Kind {
    const ALL: [Self; 8] = [
        Self::Text,
        Self::Location,
        Self::Photo,
        Self::Video,
        Self::Audio,
        Self::Voice,
        Self::Document,
        Self::Sticker,
    ];

    const fn word(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Location => "location",
            Self::Photo => "photo",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Voice => "voice",
            Self::Document => "document",
            Self::Sticker => "sticker",
        }
    }

    /// The kind of a `MessageType` of Hermes.
    fn from(value: &Value) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|kind| is_word(value, kind.word()))
    }

    /// The `MessageType` of Hermes.
    pub(super) fn object(self) -> Object {
        let word = self.word().to_uppercase();
        Object::name(&format!("gateway.platforms.event:MessageType.{word}"))
    }

    fn of(data: &Map<String, Value>) -> Self {
        let kind = text_of(data.get("mediaType"));
        match kind.as_str() {
            "location" | "live_location" => return Self::Location,
            "sticker" => return Self::Sticker,
            _ if !is_set(data, "hasMedia") => return Self::Text,
            _ => {}
        }
        // `ptt` is a voice message, and it can also have the word `audio`.
        let words = [
            ("image", Self::Photo),
            ("video", Self::Video),
            ("ptt", Self::Voice),
            ("audio", Self::Audio),
        ];
        let kind = words.into_iter().find(|(word, _)| kind.contains(word));
        kind.map_or(Self::Document, |(_, kind)| kind)
    }

    /// How the bridge calls it, and its type when the message does not say it.
    pub(super) const fn file(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Photo => Some(("image", "image/jpeg")),
            Self::Voice => Some(("audio", "audio/ogg")),
            Self::Audio => Some(("audio", "audio/mpeg")),
            Self::Video => Some(("video", "video/mp4")),
            Self::Document => Some(("document", "")),
            _ => None,
        }
    }
}

/// Gives the message to the gateway. The mark that it was read goes out beside this work, because the bridge can be
/// slow.
async fn take(bot: &Live<'_>) -> Step<()> {
    let message = Object::argument("msg_data");
    let Some(event) = bot.make("_build_message_event", [&message]).await? else {
        return Ok(());
    };
    let mark = bot.later("_send_read_receipt", [&message]).await?;
    let mark = bot.other("asyncio:create_task").later("", [mark]).await?;
    // Python forgets a task that nobody holds.
    let new = json!({(NEW.as_str()): "builtins:set", "args": [], "named": {}});
    let tasks = bot
        .part_of("__dict__.setdefault", ("_background_tasks", new))
        .await?;
    tasks.call::<()>("add", [&mark]).await?;
    if let Some(mark) = mark {
        let end = tasks.child("discard").await?;
        mark.call::<()>("add_done_callback", [end]).await?;
    }
    let kind: Value = event.field("message_type").await?;
    let take = if is_word(&kind, "text") {
        "_enqueue_text_event"
    } else {
        "handle_message"
    };
    bot.make(take, [event]).await.map(drop)
}

/// Whether a voice message in a group can call the bot by its name, so that somebody must listen to it first.
pub(super) async fn may_listen(bot: &Live<'_>, data: &Map<String, Value>) -> Step<bool> {
    if !is_set(data, "isGroup") || text_of(data.get("mediaType")) != "ptt" {
        return Ok(false);
    }
    listens(bot).await
}

async fn listens(bot: &Live<'_>) -> Step<bool> {
    let extra = bot.child("config.extra").await?;
    let is_on = "plugins.platforms.whatsapp.adapter:voice_mention_gate_enabled";
    Ok(is_true(&bot.function(is_on, [extra]).await?))
}

/// The files of the message and their types. A picture or a sound on a server comes to this computer first. A file of
/// the bridge counts only inside the folders for such files, because a false bridge could name any file.
async fn files(
    bot: &Live<'_>,
    data: &Map<String, Value>,
    kind: Kind,
) -> Step<Vec<(String, String)>> {
    let given = data.get("mediaUrls").cloned().unwrap_or_else(|| json!([]));
    let urls: Vec<String> = serde_json::from_value(given).map_err(|_| for_python())?;
    if urls.is_empty() {
        return Ok(Vec::new());
    }
    let name: String = bot.field("name").await?;
    let said = word_of(data, "mime");
    let (label, normal) = kind.file().unwrap_or(("None", ""));
    let mut files = Vec::new();
    for mut url in urls {
        let mime = if !said.is_empty() {
            said.clone()
        } else if kind == Kind::Document {
            let types = bot.other("plugins.platforms.whatsapp.adapter:SUPPORTED_DOCUMENT_TYPES");
            types.call("get", (ending(&url), UNKNOWN_FILE)).await?
        } else {
            normal.to_owned()
        };
        let is_link = ["http://", "https://"]
            .iter()
            .any(|start| url.starts_with(start));
        if is_link && matches!(kind, Kind::Photo | Kind::Voice | Kind::Audio) {
            let (load, ending) = if kind == Kind::Photo {
                (
                    "plugins.platforms.whatsapp.adapter:cache_image_from_url",
                    ".jpg",
                )
            } else {
                (
                    "plugins.platforms.whatsapp.adapter:cache_audio_from_url",
                    ".ogg",
                )
            };
            let load = bot.other(load);
            let loaded = load
                .call_named::<String>("", [&url], json!({"ext": ending}))
                .await;
            let line = match except(loaded)? {
                Ok(path) => {
                    url = path;
                    format!("[{name}] Cached user {label}: {url}")
                }
                Err(error) => format!("[{name}] Failed to cache {label}: {}", error.text()),
            };
            say_now(bot, &line).await?;
            files.push((url, mime));
        } else if kind.file().is_some() && url.starts_with('/') {
            if is_allowed(bot, &url).await? {
                let line = format!("[{name}] Using bridge-cached {label}: {url}");
                say_now(bot, &line).await?;
                files.push((url, mime));
            } else {
                let line =
                    format!("[{name}] Rejected bridge {label} path outside cache dir: {url}");
                say_now(bot, &line).await?;
            }
        } else {
            files.push((url, "unknown".to_owned()));
        }
    }
    Ok(files)
}

async fn is_allowed(bot: &Live<'_>, path: &str) -> Step<bool> {
    let ask = "plugins.platforms.whatsapp.adapter:_is_allowed_bridge_path";
    Ok(is_true(&bot.function(ask, [path]).await?))
}

/// The end of a name with its point, in small letters.
fn ending(path: &str) -> String {
    let ending = Path::new(path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy();
    if ending.is_empty() {
        String::new()
    } else {
        format!(".{}", ending.to_lowercase())
    }
}

/// The text with the content of the documents before it, and for each file whether its content is there. The first
/// `own` files belong to the message, and the others to a message that it quotes.
async fn with_documents(
    bot: &Live<'_>,
    paths: &[String],
    mut text: String,
    own: usize,
) -> Step<(String, Vec<bool>)> {
    let name: String = bot.field("name").await?;
    let mut is_inside = vec![false; paths.len()];
    for (path, is_inside) in paths.iter().zip(&mut is_inside).take(own) {
        let line = match documents::read(Path::new(path)) {
            None => continue,
            Some(Ok(Content::TooLarge(size))) => {
                format!("[{name}] Skipping text injection for {path} ({size} bytes > {MOST_BYTES})")
            }
            Some(Ok(Content::Text(content))) => {
                text = documents::before(&shown_name(path), &content, &text);
                *is_inside = true;
                format!("[{name}] Injected text content from: {path}")
            }
            Some(Err(error)) => {
                let error = HermesError::os(&error);
                format!("[{name}] Failed to read document text: {}", error.text())
            }
        };
        say_now(bot, &line).await?;
    }
    Ok((text, is_inside))
}

/// The name of the file as the person wrote it. The bridge puts `doc_` and a number before it.
fn shown_name(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    name.splitn(3, '_').nth(2).unwrap_or(&name).to_owned()
}

/// The files of the message that this one quotes. WhatsApp sends only a small picture of them, so they come from the
/// memory of the bridge, or for a message of the bot from its own list.
async fn quoted_files(
    bot: &Live<'_>,
    data: &Map<String, Value>,
    id: &Value,
) -> Step<Vec<(String, Value)>> {
    let mime = match word_of(data, "quotedMediaType").as_str() {
        "image" => "image/jpeg",
        "video" | "gif" => "video/mp4",
        "audio" | "ptt" => "audio/ogg",
        "sticker" => "image/webp",
        _ => UNKNOWN_FILE,
    };
    let paths = data.get("quotedMediaUrls").filter(|paths| is_true(paths));
    let paths = paths.and_then(members).cloned().unwrap_or_default();
    if paths.is_empty() && id.is_null() {
        return Ok(Vec::new());
    }
    let name: String = bot.field("name").await?;
    let mut files = Vec::new();
    for path in &paths {
        if let Some(path) = path.as_str().filter(|path| path.starts_with('/'))
            && is_allowed(bot, path).await?
        {
            files.push((path.to_owned(), json!(mime)));
        } else {
            let path = str_of(path);
            let line = format!("[{name}] Rejected quoted-media path outside cache dir: {path}");
            say_now(bot, &line).await?;
        }
    }
    if files.is_empty() && !id.is_null() {
        let chat = data.get("chatId").cloned().unwrap_or_else(|| "".into());
        let find = "gateway.rich_sent_store:lookup_media";
        let found: Vec<Tuple<(String, Value)>> = bot.function(find, (chat, str_of(id))).await?;
        files = found.into_iter().map(|file| file.items).collect();
    }
    for (path, _) in &files {
        say_now(
            bot,
            &format!("[{name}] Attached quoted-reply media: {path}"),
        )
        .await?;
    }
    Ok(files)
}

/// The voice message of a group without a text, when it calls the bot by its name. `None` is each other message.
async fn spoken_name(bot: &Live<'_>, data: &Map<String, Value>) -> Step<Option<Vec<String>>> {
    let text = word_of(data, "body").to_lowercase();
    if text_of(data.get("mediaType")) != "ptt" || !["", VOICE_PLACE].contains(&text.as_str()) {
        return Ok(None);
    }
    let Some(patterns) = bot.child("_mention_patterns").await? else {
        return Ok(None);
    };
    if !patterns.is_true().await? || !listens(bot).await? {
        return Ok(None);
    }
    let message = Object::argument(DATA);
    let named = json!({"spoken_mention": true});
    let is_for_bot = bot
        .call_named("_should_process_message", [&message], named)
        .await?;
    if !is_true(&is_for_bot) {
        return Ok(None);
    }
    let voice = Kind::Voice.object();
    let files: Tuple<(Vec<String>, Value)> =
        bot.call("_collect_bridge_media", (&message, voice)).await?;
    let is_path = |path: &String| path.starts_with('/');
    let paths: Vec<_> = files.items.0.into_iter().filter(is_path).collect();
    // The bridge needs its own files again when somebody quotes the message.
    let own = data
        .get("mediaUrls")
        .and_then(members)
        .into_iter()
        .flatten();
    let own: Vec<_> = own
        .filter(|url| url.as_str().is_some_and(|url| url.starts_with('/')))
        .collect();
    let named = json!({
        "adapter": bot, "keep": {"$set": own, "frozen": true},
        "source": place(bot, data, "group").await?,
    });
    let listen = bot.other("plugins.platforms.whatsapp.adapter:spoken_mention_clips");
    let clips: Vec<String> = listen.call_named("", (paths, patterns), named).await?;
    Ok(Some(clips).filter(|clips| !clips.is_empty()))
}

/// Where the message is from, as the gateway knows it.
async fn place<'a>(bot: &Live<'a>, data: &Map<String, Value>, chat: &str) -> Step<Live<'a>> {
    let named = json!({
        "chat_id": data.get("chatId").unwrap_or(&json!("")), "chat_name": data.get("chatName"), "chat_type": chat,
        "user_id": data.get("senderId"), "user_name": data.get("senderName"), "message_id": data.get("messageId"),
    });
    bot.part_of_named("build_source", (), named).await
}

/// The message in the form of the gateway, or nothing if the bot does not answer it.
async fn event(bot: &Live<'_>, data: &Map<String, Value>) -> Step<Value> {
    let message = Object::argument(DATA);
    let is_for_bot = is_true(&bot.call("_should_process_message", [&message]).await?);
    let clips = if is_for_bot {
        None
    } else {
        let Some(clips) = spoken_name(bot, data).await? else {
            return Ok(Value::Null);
        };
        Some(clips)
    };
    let is_spoken = clips.is_some();
    let kind = Kind::of(data);
    let is_group = is_set(data, "isGroup");
    let source = place(bot, data, if is_group { "group" } else { "dm" }).await?;
    let (mut paths, mut types) = if let Some(clips) = clips {
        let mime = data.get("mime").filter(|mime| is_true(mime));
        let mime = mime.cloned().unwrap_or_else(|| "audio/ogg".into());
        let types = vec![mime; clips.len()];
        (clips, types)
    } else {
        let files = bot
            .call("_collect_bridge_media", (&message, kind.object()))
            .await?;
        let Tuple { items }: Tuple<(Vec<String>, Vec<Value>)> = files;
        items
    };
    let mut text = match data.get("body") {
        Some(Value::String(text)) => text.clone(),
        None => String::new(),
        Some(_) => return Err(for_python()),
    };
    if is_group {
        text = without_bot(&text, data);
    }
    if data
        .get("mediaType")
        .and_then(Value::as_str)
        .is_some_and(|kind| FROM_OTHERS.contains(&kind))
    {
        // An `@` in a card must not open a file.
        let inert = "plugins.platforms.whatsapp.adapter:inert_references";
        text = bot.function(inert, [text]).await?;
    }
    let is_voice = kind == Kind::Voice && !paths.is_empty();
    if is_voice && strip(&text).to_lowercase() == VOICE_PLACE {
        text.clear();
    }
    let is_answer = is_set(data, "hasQuotedMessage");
    let quoted = data
        .get("quotedMessageId")
        .filter(|_| is_answer)
        .unwrap_or(&Value::Null);
    let own = paths.len();
    if is_answer {
        for (path, mime) in quoted_files(bot, data, quoted).await? {
            paths.push(path);
            types.push(mime);
        }
    }
    let mut is_inside = Vec::new();
    if kind == Kind::Document && !paths.is_empty() && !is_command(bot, &text).await? {
        (text, is_inside) = with_documents(bot, &paths, text, own).await?;
    }
    let mut about = Map::new();
    let native = word_of(data, "nativeType");
    if !native.is_empty() {
        about.insert("whatsapp_native_type".into(), native.into());
    }
    if let Some(native) = data
        .get("nativeMetadata")
        .filter(|part| part.is_object() && is_true(part))
    {
        about.insert("whatsapp_native".into(), native.clone());
    }
    if is_set(data, "fromOwner") {
        about.insert("whatsapp_from_owner".into(), true.into());
        if !text.starts_with(BY_OWNER) {
            text.insert_str(0, BY_OWNER);
        }
    }
    let quoted_text = Some(word_of(data, "quotedText")).filter(|text| !text.is_empty());
    let author = bare_id(&text_of(data.get("quotedParticipant")));
    let author = Some(author).filter(|author| is_answer && !author.is_empty());
    Ok(json!({
        (NEW.as_str()): "plugins.platforms.whatsapp.adapter:MessageEvent", "args": [], "named": {
            "text": text, "message_type": kind.object(), "source": source, "raw_message": message,
            "message_id": data.get("messageId"), "media_urls": paths, "media_types": types,
            "media_text_inlined": is_inside, "metadata": about,
            "reply_to_message_id": (!quoted.is_null()).then(|| str_of(quoted)), "reply_to_text": quoted_text,
            "reply_to_author_id": author, "reply_to_is_own_message": is_answer && is_answer_to_bot(data),
            "reply_expected": is_spoken.then_some(true),
        },
    }))
}

async fn is_command(bot: &Live<'_>, text: &str) -> Step<bool> {
    let ask = "plugins.platforms.whatsapp.adapter:caption_is_command";
    Ok(is_true(&bot.function(ask, [text]).await?))
}
