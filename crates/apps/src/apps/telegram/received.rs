//! Files that people send to the bot: a photo, a voice, a video, a document or a sticker.
//!
//! Telegram keeps the address of a file for about one hour, so the adapter takes each file at once. The content of a
//! file stays in Python: Rust has only its name, its size and its place on the disk.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    batches::read,
    buttons::words,
    errors::Problem,
    message::{Message, fields, needs},
};
use crate::rules::values::NEW;
use crate::{
    access::ask::is_a,
    delivery::caught,
    pattern::Pattern,
    python::{strip, whole_number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{HermesPath, Object, Tuple, is_true, to_text},
    },
};

const FETCH: &str = "plugins.platforms.telegram.telegram_media_fetch";
const KIND: &str = "gateway.platforms.event:MessageType";
/// The most bytes of a file, when the adapter has no own limit.
const MOST: i64 = 20 * MIB;
const MIB: i64 = 1024 * 1024;
/// The most bytes of a text that the agent gets inside the message.
const MOST_TEXT: usize = 100 * 1024;

static TOKEN: Pattern = Pattern::new(r"^\d+:[A-Za-z0-9_-]+$", "");
static NOT_IN_A_NAME: Pattern = Pattern::new(r"[^\w.\- ]", "");

/// The fields of the files of a message. `photo` has the same picture in some sizes, and the last one is the largest.
macro_rules! files {
    ($on:literal) => {
        fields!(
            $on,
            "photo[file_size]",
            "video",
            "video.file_name",
            "video.file_size",
            "video_note",
            "video_note.file_name",
            "video_note.file_size",
            "voice",
            "voice.file_name",
            "voice.file_size",
            "audio",
            "audio.file_name",
            "audio.file_size",
            "document",
            "document.file_name",
            "document.file_size",
            "document.mime_type"
        )
    };
}
pub(super) use files;

/// A file of a message.
pub(super) struct File<'a> {
    pub(super) it: Live<'a>,
    /// The kind of the file for the cache. A document can be each kind.
    kind: Option<&'static str>,
    size: Value,
    name: String,
    form: String,
}

impl<'a> File<'a> {
    /// The file in this field of the message.
    fn of(
        message: &Message<'a>,
        field: &'static str,
        kind: Option<&'static str>,
    ) -> Done<Option<Self>> {
        if !message.has(field)? {
            return Ok(None);
        }
        let part = |name: &str| message.text(&format!("{field}.{name}"));
        Ok(Some(Self {
            it: message.live(field),
            kind,
            size: message.get(&format!("{field}.file_size"))?,
            name: if ["audio", "document"].contains(&field) {
                part("file_name")?
            } else {
                String::new()
            },
            form: if field == "document" {
                part("mime_type")?.to_lowercase()
            } else {
                String::new()
            },
        }))
    }

    /// The largest picture of a photo.
    pub(super) async fn photo(message: &Message<'a>) -> Done<Option<Self>> {
        let sizes = message.get("photo[file_size]")?;
        let Some(last) = sizes.as_array().and_then(|sizes| sizes.last()) else {
            return Ok(None);
        };
        let size = last.get("file_size").cloned().unwrap_or_default();
        let it = message.live("photo").part_of("__getitem__", [-1]).await?;
        Ok(Some(Self {
            it,
            kind: Some("image"),
            size,
            name: String::new(),
            form: String::new(),
        }))
    }

    /// The file of a message in a group that the bot only reads. A message has at most one.
    async fn any(message: &Message<'a>) -> Done<Option<Self>> {
        if let Some(photo) = Self::photo(message).await? {
            return Ok(Some(photo));
        }
        let set = |file: Option<Self>, name: &str, form: &str| {
            file.map(|file| Self {
                name: name.to_owned(),
                form: form.to_owned(),
                ..file
            })
        };
        for field in ["video", "video_note"] {
            if let Some(video) = set(Self::of(message, field, Some("video"))?, "", "video/mp4") {
                return Ok(Some(video));
            }
        }
        if let Some(voice) = set(
            Self::of(message, "voice", Some("audio"))?,
            "voice.ogg",
            "audio/ogg",
        ) {
            return Ok(Some(voice));
        }
        match Self::of(message, "audio", Some("audio"))? {
            Some(audio) => Ok(Some(audio)),
            None => Self::of(message, "document", None),
        }
    }
}

/// The number of bytes that Telegram gives, or 0.
fn bytes(size: &Value) -> i64 {
    whole_number(size).unwrap_or(0)
}

/// The end of a name with its dot and in small letters, such as `.pdf`.
pub(super) fn ending(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or_default();
    // A dot at the start makes a hidden file and no ending.
    let start = name.len() - name.trim_start_matches('.').len();
    name[start..]
        .rfind('.')
        .map_or_else(String::new, |dot| name[start + dot..].to_lowercase())
}

/// The first of these endings that the path has.
fn known_ending(path: &str, known: &[&str], default: &str) -> String {
    let path = path.to_lowercase();
    known
        .iter()
        .find(|ending| path.ends_with(**ending))
        .map_or(default, |ending| ending)
        .to_owned()
}

/// `f"{text}\n\n{note}"`, or one of them if the other one is empty.
pub(super) fn with_note(text: &str, note: &str) -> String {
    match (text, note) {
        (text, "") => text.to_owned(),
        ("", note) => note.to_owned(),
        (text, note) => format!("{text}\n\n{note}"),
    }
}

/// Changes some fields of an object with one step of Python.
pub(super) async fn change<const N: usize>(
    object: &Live<'_>,
    fields: [(&str, Value); N],
) -> Done<()> {
    let steps = fields.map(|(name, value)| {
        json!({(NEW.as_str()): "builtins:setattr", "args": [object, name, value], "named": {}})
    });
    object.function("builtins:list", [steps.to_vec()]).await
}

pub(super) fn kind_of_event(kind: &str) -> Value {
    Object::name(&format!("{KIND}.{kind}")).into()
}

/// The copy of a file on this computer, when the Bot API server runs here too. It gives its own path, and the part
/// after the token is the same in the folder of the person.
fn local_copy(path: &str, root: &str) -> Option<PathBuf> {
    let path = path.split_once("://").map_or(path, |(_, rest)| {
        rest.find('/').map_or("", |start| &rest[start..])
    });
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8_lossy()
        .replace('\\', "/");
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let token = parts.iter().position(|part| TOKEN.is_in(part))?;
    if token == parts.len() - 1 || parts.contains(&"..") {
        return None;
    }
    let root = match (root.strip_prefix('~'), std::env::home_dir()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            home.join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(root),
    };
    let rest: PathBuf = parts[token + 1..].iter().collect();
    [root.join(parts[token]).join(&rest), root.join(rest)]
        .into_iter()
        .find(|path| path.is_file())
}

/// Whether one more try can help. A no of Telegram stays a no, and a full pool of connections needs more time.
async fn can_help(problem: &Problem<'_>) -> Done<bool> {
    const CLASSES: [&str; 5] = [
        "ReadTimeout",
        "ReadError",
        "ConnectTimeout",
        "ConnectError",
        "RemoteProtocolError",
    ];
    if problem.is_bad_request().await
        || problem.is_login().await
        || problem.is_pool_timeout().await?
    {
        return Ok(false);
    }
    Ok(problem.is_network().await || CLASSES.contains(&problem.error.class_name()))
}

/// Loads a file from Telegram: the object with its path, and its content.
async fn load<'a>(
    near: &Live<'a>,
    file: &Live<'a>,
    what: &str,
    root: Option<&str>,
) -> Done<(Live<'a>, Live<'a>)> {
    let waits: Tuple<Vec<Value>> = near
        .other(&format!("{FETCH}:FETCH_RETRY_DELAYS"))
        .field("")
        .await?;
    let tries = waits.items.len() + 1;
    let mut waits = waits.items.into_iter();
    let mut number = 0;
    loop {
        number += 1;
        let mut is_local = false;
        let work = async {
            let found = file.part_of("get_file", ()).await?;
            if let Some(root) = root {
                is_local = true;
                let path: Value = found.known_field("file_path").await?.unwrap_or_default();
                let path = to_text(&path)
                    .filter(|_| is_true(&path))
                    .unwrap_or_default();
                if let Some(path) = local_copy(&path, root) {
                    let path = near.other("pathlib:Path").part_of("", [path]).await?;
                    let read = path.part("read_bytes").await?;
                    return Ok((
                        found,
                        near.other("asyncio:to_thread").part_of("", [read]).await?,
                    ));
                }
                is_local = false;
            }
            let content = found.part_of("download_as_bytearray", ()).await?;
            Ok((
                found,
                near.other("builtins:bytes").part_of("", [content]).await?,
            ))
        };
        let error = match caught(work.await)? {
            Ok(loaded) => return Ok(loaded),
            Err(error) => error,
        };
        let problem = Problem::new(near, error).await?;
        let Some(wait) = waits.next() else {
            return Err(problem.error);
        };
        if !can_help(&problem).await? {
            return Err(problem.error);
        }
        // The path of a local file can have the token of the bot.
        let shown = if is_local {
            problem.error.class_name().to_owned()
        } else {
            problem.safe_text().await
        };
        tracing::warn!(
            "[Telegram] {what}: fetch failed on attempt {number}/{tries} ({shown}), retrying in {}s",
            crate::python::str_of(&wait)
        );
        near.function::<()>("asyncio:sleep", [wait]).await?;
    }
}

/// What came of the file of a message that the bot only reads, or of an answered one.
enum Copy<'a> {
    None,
    /// The size, as Telegram gives it.
    TooLarge(Value),
    Failed,
    /// It is no picture.
    Unreadable,
    Ready(Live<'a>),
}

impl<'a> Copy<'a> {
    /// The two things that the function of Hermes gives back.
    fn read(status: &str, size: Value, copy: Option<Live<'a>>) -> Self {
        match (status, copy) {
            ("ok", Some(copy)) => Self::Ready(copy),
            ("oversized", _) => Self::TooLarge(size),
            ("failed", _) => Self::Failed,
            ("unreadable", _) => Self::Unreadable,
            _ => Self::None,
        }
    }

    fn shown(self) -> Value {
        let items = match self {
            Self::None => json!(["none", null]),
            Self::TooLarge(size) => json!(["oversized", size]),
            Self::Failed => json!(["failed", null]),
            Self::Unreadable => json!(["unreadable", null]),
            Self::Ready(copy) => json!(["ok", copy]),
        };
        json!({"$tuple": items})
    }
}

/// The texts of a copy in the cache.
struct Kept {
    kind: String,
    path: String,
    form: Value,
    name: String,
}

impl Kept {
    async fn of(copy: &Live<'_>) -> Done<Self> {
        let text = |value: Value| to_text(&value).ok_or_else(for_python);
        let [kind, path, form, name] =
            read(copy, ["kind", "path", "media_type", "display_name"]).await?;
        Ok(Self {
            kind: text(kind)?,
            path: text(path)?,
            form,
            name: text(name)?,
        })
    }
}

/// The ending of a name, or the one that belongs to the form of the file.
fn ending_or_form(name: &str, form: &str) -> String {
    let end = ending(name);
    if !end.is_empty() || form.is_empty() {
        return end;
    }
    let picture = if form == "image/jpg" {
        Some(".jpg")
    } else {
        picture_ending(form)
    };
    picture
        .or_else(|| document_ending(form))
        .unwrap_or_default()
        .to_owned()
}

impl<'a> Adapter<'a> {
    /// The most bytes of a file that the bot takes.
    fn most_bytes(&self) -> i64 {
        self.setting::<Value>("_max_doc_bytes")
            .as_ref()
            .and_then(whole_number)
            .unwrap_or(MOST)
    }

    /// The folder of a Bot API server on this computer.
    fn root(&self) -> Option<String> {
        let extra: Value = self.setting("config.extra")?;
        let root = extra
            .get("local_bot_api_root")
            .filter(|root| is_true(root))
            .and_then(to_text)?;
        Some(strip(&root).to_owned()).filter(|root| !root.is_empty())
    }

    /// Loads a file: its path on the server of Telegram, and its content.
    pub(super) async fn load(&self, file: &Live<'a>, what: &str) -> Done<(String, Live<'a>)> {
        let fetch = self.it.other(&format!("{ADAPTER}:fetch_telegram_file"));
        let loaded = fetch.part_of("", (file, what, self.root())).await?;
        let path: Option<Value> = match loaded.item(0).await? {
            Some(found) => found.known_field("file_path").await?,
            None => None,
        };
        let path = path
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let content = loaded.item(1).await?;
        let missing = || HermesError::new("builtins:TypeError", "the file has no content");
        Ok((path, content.ok_or_else(missing)?))
    }

    /// Keeps the content of a file in the cache of Hermes, and gives its path.
    async fn keep(&self, kind: &str, content: &Live<'a>, ending: &str) -> Done<String> {
        let keep = self
            .it
            .other(&format!("{ADAPTER}:cache_{kind}_from_bytes_async"));
        keep.call_named("", [content], json!({"ext": ending})).await
    }

    /// The copy of the file of a message that is not for the bot, or that the person answered.
    async fn copy(&self, message: &Message<'a>, what: &str) -> Done<Copy<'a>> {
        let Some(file) = File::any(message).await? else {
            return Ok(Copy::None);
        };
        if !(1..=self.most_bytes()).contains(&bytes(&file.size)) {
            return Ok(Copy::TooLarge(file.size));
        }
        let work = async {
            let (path, content) = self.load(&file.it, what).await?;
            let mut name = file.name;
            if name.is_empty() {
                path.rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut name);
            }
            let named =
                json!({"filename": name, "mime_type": file.form, "default_kind": file.kind});
            let keep = self
                .it
                .other("gateway.platforms.base:cache_media_bytes_async");
            keep.make_named("", [content], named).await
        };
        match caught(work.await)? {
            Ok(Some(copy)) => Ok(Copy::Ready(copy)),
            Ok(None) => Ok(Copy::Unreadable),
            Err(error) => {
                let error = Problem::new(&self.it, error).await?.safe_text().await;
                tracing::warn!("[Telegram] Failed to cache {what}: {error}");
                Ok(Copy::Failed)
            }
        }
    }

    /// The same through the name in Hermes, because a test has its own one.
    async fn copy_of(&self, message: Object, what: &str) -> Done<Copy<'a>> {
        let copy = self
            .it
            .part_of("_download_observed_media", (message, what))
            .await?;
        let status: String = copy.value(0).await?;
        if status == "ok" {
            return Ok(Copy::read(&status, Value::Null, copy.item(1).await?));
        }
        Ok(Copy::read(&status, copy.value(1).await?, None))
    }

    /// Adds a copy to the event for the agent. `sets_kind` means that the first file gives the kind of the message.
    async fn attach(
        &self,
        event: &Live<'a>,
        copy: &Kept,
        note: &str,
        line: &str,
        sets_kind: bool,
    ) -> Done<()> {
        const FLAGS: &str = "plugins.platforms.telegram.telegram_batching:pad_inline_flags";
        let mut flags: Vec<Value> = event.function(FLAGS, [event]).await?;
        flags.push(false.into());
        event.call::<()>("media_urls.append", [&copy.path]).await?;
        event.call::<()>("media_types.append", [&copy.form]).await?;
        let text: Value = event.field("text").await?;
        let text = with_note(text.as_str().unwrap_or_default(), note);
        change(
            event,
            [("media_text_inlined", flags.into()), ("text", text.into())],
        )
        .await?;
        let kind = match copy.kind.as_str() {
            "image" => Some("PHOTO"),
            "video" => Some("VIDEO"),
            "audio" => Some("AUDIO"),
            _ => None,
        };
        if let Some(kind) = kind.filter(|_| sets_kind)
            && event.part("media_urls").await?.length().await? == 1
        {
            event.set("message_type", kind_of_event(kind)).await?;
        }
        tracing::info!("[Telegram] Cached {line} {} at {}", copy.kind, copy.path);
        Ok(())
    }

    /// Adds the file of a message in a group that is not for the bot. The agent sees only a note about it.
    pub(super) async fn keep_observed(&self, message: Object, event: &Live<'a>) -> Done<()> {
        let note = match self.copy_of(message, "observed group media").await? {
            Copy::TooLarge(size) => {
                let size = crate::python::str_of(&size);
                tracing::info!("[Telegram] Observed group attachment skipped (size={size})");
                let most = self.most_bytes() / MIB;
                format!(
                    "[Observed Telegram attachment too large or unverifiable. Maximum: {most} MB.]"
                )
            }
            Copy::Unreadable => {
                "[Observed Telegram attachment could not be read, not cached.]".to_owned()
            }
            Copy::Ready(copy) => {
                let note = observed_note(&copy).await?;
                let copy = Kept::of(&copy).await?;
                let known =
                    json!({"kind": copy.kind, "name": copy.name, "length": note.chars().count()});
                change(
                    event,
                    [
                        ("media_urls", json!([])),
                        ("media_types", json!([])),
                        ("media_text_inlined", json!([])),
                        ("_observed_media", known),
                    ],
                )
                .await?;
                return self
                    .attach(event, &copy, &note, "observed group", true)
                    .await;
            }
            Copy::None | Copy::Failed => return Ok(()),
        };
        add_text(event, &note).await
    }

    /// Adds the file of the answered message. A person can ask about an older file in this way.
    async fn keep_answered(&self, event: &Live<'a>, is_spoken: bool) -> Done<()> {
        const TYPED: &str = "_telegram_typed_text";
        const TYPED_TO_VOICE: &str = "_telegram_replied_voice_typed_text";
        // The text that the person wrote. An answer to a question of the agent is this text, without the notes.
        let text: Value = event.field("text").await?;
        let text = text.as_str().unwrap_or_default().to_owned();
        let typed: Value = event
            .call("__dict__.setdefault", (TYPED, strip(&text)))
            .await?;
        let note = match self
            .copy_of(Object::argument("msg.reply_to_message"), "replied-to media")
            .await?
        {
            Copy::Ready(copy) => {
                let copy = Kept::of(&copy).await?;
                let mut note = format!(
                    "[Replied-to {} '{}' saved at: {}]",
                    copy.kind, copy.name, copy.path
                );
                if is_spoken {
                    event.set(TYPED_TO_VOICE, typed).await?;
                    note.push_str(" [Any transcript quoted above is that replied-to voice note, not this message.]");
                }
                return self
                    .attach(event, &copy, &note, "replied-to", !is_spoken)
                    .await;
            }
            Copy::TooLarge(size) => {
                let size = crate::python::str_of(&size);
                tracing::info!("[Telegram] Replied-to attachment skipped (size={size})");
                let most = self.most_bytes() / MIB;
                format!(
                    "[Replied-to Telegram attachment too large or unverifiable, not cached. Maximum: {most} MB.]"
                )
            }
            Copy::Failed => {
                "[Replied-to Telegram attachment could not be downloaded, not cached.]".to_owned()
            }
            Copy::Unreadable => {
                tracing::info!("[Telegram] Replied-to attachment unreadable, not cached");
                "[Replied-to Telegram attachment could not be read, not cached.]".to_owned()
            }
            Copy::None => return Ok(()),
        };
        event.set("text", with_note(&text, &note)).await
    }

    /// Tells the person and the agent that a file did not arrive.
    async fn tell_failure(
        &self,
        message: &Live<'a>,
        event: &Live<'a>,
        (kind, name): (&str, Option<&str>),
        class: &str,
    ) -> Done<()> {
        let near = &self.it;
        let source = event.child("source").await?;
        let work = async {
            let name = match name.filter(|name| !name.is_empty()) {
                Some(name) => words(near, "media.named_suffix", json!({"name": name})).await?,
                None => String::new(),
            };
            let shown = match kind {
                "attachment" => Some("media.kind_attachment"),
                "photo" => Some("media.kind_photo"),
                "voice message" => Some("media.kind_voice"),
                "audio file" => Some("media.kind_audio"),
                "video file" | "video note" => Some("media.kind_video"),
                _ => None,
            };
            let shown = match shown {
                Some(key) => words(near, key, json!({})).await?,
                None => kind.to_owned(),
            };
            let named = json!({"kind": shown, "name": name, "error": class});
            let text = words(near, "media.download_failed", named).await?;
            let text: Option<String> = near.call("warning_text", [text]).await?;
            let text = text.filter(|text| !text.is_empty());
            if let Some(text) = &text {
                let tell = async {
                    near.call::<()>("_accept_update", ()).await?;
                    message.call::<()>("reply_text", [text]).await
                };
                if let Err(error) = caught(tell.await)? {
                    let error = Problem::new(near, error).await?.safe_text().await;
                    tracing::warn!(
                        "[Telegram] Failed to notify user about {kind} cache failure: {error}"
                    );
                }
            }
            let note = format!(
                "[The user attempted to send a {kind}{name} but it could not be downloaded"
            );
            let note = if text.is_some() {
                format!("{note} ({class}); they have been asked to retry.]")
            } else {
                format!("{note}.]")
            };
            add_text(event, &note).await
        };
        near.within("_media_delivery_scope", [source], work).await
    }

    /// Takes a voice, a sound or a video. A file that is too large leaves only a note.
    pub(super) async fn keep_sound(
        &self,
        message: &Live<'a>,
        event: &Live<'a>,
        file: &Sound<'a>,
    ) -> Done<()> {
        let Sound {
            it,
            size,
            name,
            label,
            kind,
            ..
        } = file;
        let work = async {
            let label = if name.is_empty() {
                (*label).clone()
            } else {
                format!("{label} '{name}'")
            };
            if let Some(note) = self.too_large(size, &label) {
                note_for_item(event, &note).await?;
                let size = crate::python::str_of(size);
                tracing::info!("[Telegram] Skipped oversized user {kind} (size={size})");
                return Ok(());
            }
            let (path, content) = self.load(it, &format!("user {kind}")).await?;
            let (path, form) = if *kind == "video" {
                let ending = known_ending(&path, &VIDEOS.map(|(ending, _)| ending), &file.ending);
                let form = video_form(&ending).unwrap_or("video/mp4").to_owned();
                (self.keep("video", &content, &ending).await?, form)
            } else {
                (
                    self.keep("audio", &content, &file.ending).await?,
                    file.form.clone(),
                )
            };
            change(
                event,
                [
                    ("media_urls", json!([path])),
                    ("media_types", json!([form])),
                ],
            )
            .await?;
            tracing::info!("[Telegram] Cached user {kind} at {path}");
            Ok(())
        };
        if let Err(error) = caught(work.await)? {
            let problem = Problem::new(&self.it, error).await?;
            tracing::warn!(
                "[Telegram] Failed to cache {kind}: {}",
                problem.safe_text().await
            );
            self.tell_failure(message, event, (label, None), problem.error.class_name())
                .await?;
        }
        Ok(())
    }

    /// The note about a file that is too large. Without a size, the file may come.
    pub(super) fn too_large(&self, size: &Value, label: &str) -> Option<String> {
        let most = self.setting::<Value>("_max_doc_bytes").filter(is_true);
        let most = most.as_ref().and_then(whole_number).unwrap_or(MOST);
        let size = bytes(size);
        (size > most).then(|| large_note(label, size, most))
    }

    /// Takes a photo, and gives it to the batch of photos.
    pub(super) async fn keep_photo(&self, file: &File<'a>, event: &Live<'a>) -> Done<()> {
        let (path, content) = self.load(&file.it, "photo").await?;
        let ending = known_ending(&path, &[".png", ".webp", ".gif", ".jpeg", ".jpg"], ".jpg");
        let path = self.keep("image", &content, &ending).await?;
        let form = format!("image/{}", ending.trim_start_matches('.'));
        change(
            event,
            [
                ("media_urls", json!([path])),
                ("media_types", json!([form])),
            ],
        )
        .await?;
        tracing::info!("[Telegram] Cached user photo at {path}");
        Ok(())
    }

    pub(super) async fn photo_failed(
        &self,
        message: &Live<'a>,
        event: &Live<'a>,
        error: HermesError,
    ) -> Done<()> {
        let problem = Problem::new(&self.it, error).await?;
        tracing::warn!(
            "[Telegram] Failed to cache photo: {}",
            problem.safe_text().await
        );
        self.tell_failure(message, event, ("photo", None), problem.error.class_name())
            .await
    }

    /// Takes a document. `true` means that it is a picture, and that the event is on its way.
    pub(super) async fn keep_document(
        &self,
        message: &Message<'a>,
        on: &Live<'a>,
        event: &Live<'a>,
    ) -> Done<bool> {
        let given: Value = message.get("document.file_name")?;
        let work = async {
            let file = File::of(message, "document", None)?.ok_or_else(for_python)?;
            self.document(&file, message.get("document.mime_type")?, on, event)
                .await
        };
        let error = match caught(work.await)? {
            Ok(is_done) => return Ok(is_done),
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        tracing::warn!(
            "[Telegram] Failed to cache document: {}",
            problem.safe_text().await
        );
        let name = to_text(&given).filter(|_| is_true(&given));
        self.tell_failure(
            on,
            event,
            ("attachment", name.as_deref()),
            problem.error.class_name(),
        )
        .await?;
        Ok(false)
    }

    /// A picture as a document goes the way of a photo.
    async fn picture_document(
        &self,
        file: &File<'a>,
        mut end: String,
        shown: &str,
        message: &Live<'a>,
        event: &Live<'a>,
    ) -> Done<bool> {
        let form = file.form.as_str();
        let (_, content) = self.load(&file.it, "image document").await?;
        if !is_picture_ending(&end) {
            let ending = if form == "image/jpg" {
                Some(".jpg")
            } else {
                picture_ending(form)
            };
            ending.unwrap_or(".jpg").clone_into(&mut end);
        }
        let path = match caught(self.keep("image", &content, &end).await)? {
            Ok(path) => path,
            Err(error) if is_a(&self.it, &error, &["builtins:ValueError"]).await? => {
                let error = Problem::new(&self.it, error).await?.safe_text().await;
                tracing::warn!("[Telegram] Failed to cache image document: {error}");
                let note = format!("Image document '{shown}' could not be read as an image.");
                return note_for_item(event, &note).await.map(|()| false);
            }
            Err(error) => return Err(error),
        };
        let form = if form.starts_with("image/") {
            form
        } else {
            picture_form(&end).unwrap_or("image/jpeg")
        };
        set_file(event, &path, form, "PHOTO").await?;
        tracing::info!("[Telegram] Cached user image-document at {path}");
        self.it
            .call::<()>("_route_photo_event", (message, event))
            .await?;
        Ok(true)
    }

    async fn document(
        &self,
        file: &File<'a>,
        given: Value,
        message: &Live<'a>,
        event: &Live<'a>,
    ) -> Done<bool> {
        let (name, form) = (file.name.as_str(), file.form.as_str());
        let mut end = ending_or_form(name, form);
        let shown = [name, form, &end, "unknown"]
            .into_iter()
            .find(|text| !text.is_empty());
        let shown = shown.unwrap_or_default().to_owned();
        let most = self
            .setting::<i64>("_max_doc_bytes")
            .ok_or_else(for_python)?;
        let size = whole_number(&file.size).filter(|size| *size != 0);
        if size.is_none_or(|size| size > most) {
            tracing::info!(
                "[Telegram] Document too large: {} bytes",
                crate::python::str_of(&file.size)
            );
            let most = most / MIB;
            let note = format!(
                "Document '{shown}' is too large or its size could not be verified. Maximum: {most} MB."
            );
            return note_for_item(event, &note).await.map(|()| false);
        }
        if is_picture(name, form) || is_picture_ending(&end) {
            return self
                .picture_document(file, end, &shown, message, event)
                .await;
        }
        if end.is_empty() && is_true(&given) {
            let given = to_text(&given).ok_or_else(for_python)?;
            let video = VIDEOS
                .iter()
                .find(|(_, form)| *form == given)
                .map(|(ending, _)| *ending);
            let picture = PICTURES
                .iter()
                .find(|(_, form)| *form == given)
                .map(|(ending, _)| *ending);
            video.or(picture).unwrap_or_default().clone_into(&mut end);
        }
        if let Some(form) = video_form(&end) {
            let (_, content) = self.load(&file.it, "video document").await?;
            let path = self.keep("video", &content, &end).await?;
            set_file(event, &path, form, "VIDEO").await?;
            tracing::info!("[Telegram] Cached user video document at {path}");
            return Ok(false);
        }
        let (_, content) = self.load(&file.it, "document").await?;
        let or_ending = |other: &str| {
            if end.is_empty() {
                other.to_owned()
            } else {
                end.clone()
            }
        };
        let or_name = |other: &str| {
            if name.is_empty() {
                format!("document{}", or_ending(other))
            } else {
                name.to_owned()
            }
        };
        let named = json!({"filename": or_name(".bin"), "mime_type": form});
        let keep = self
            .it
            .other("gateway.platforms.base:cache_media_bytes_async");
        let Some(copy) = keep.make_named("", [&content], named).await? else {
            let note = format!("Document '{shown}' could not be cached.");
            return note_for_item(event, &note).await.map(|()| false);
        };
        let copy = Kept::of(&copy).await?;
        change(
            event,
            [
                ("media_urls", json!([copy.path])),
                ("media_types", json!([copy.form])),
                // The change to yes comes after the text is in the message.
                ("media_text_inlined", json!([false])),
            ],
        )
        .await?;
        if copy.kind == "audio" {
            event.set("message_type", kind_of_event("AUDIO")).await?;
        }
        let shown = to_text(&copy.form).ok_or_else(for_python)?;
        tracing::info!(
            "[Telegram] Cached user {} at {} ({shown})",
            copy.kind,
            copy.path
        );
        if TEXTS.contains(&&*end) || form.starts_with("text/") {
            self.show_text(&content, &or_name(".txt"), event).await?;
        }
        Ok(false)
    }

    /// Puts the content of a text file into the message. A long text stays in its file.
    async fn show_text(&self, content: &Live<'a>, name: &str, event: &Live<'a>) -> Done<()> {
        if content.length().await? > MOST_TEXT {
            return Ok(());
        }
        let text: Value = event.field("text").await?;
        // A command must stay at the start of the message.
        let is_command = format!("{ADAPTER}:caption_is_command");
        if self.it.function::<bool>(&is_command, [text]).await? {
            return Ok(());
        }
        match caught(content.call::<String>("decode", ["utf-8"]).await)? {
            Ok(text) => {
                let name = NOT_IN_A_NAME.replace(name, |_| "_".to_owned());
                let add = format!("{ADAPTER}:inline_item_text");
                let text = format!("[Content of {name}]:\n{text}");
                self.it.function(&add, (event, text)).await
            }
            // It is no text. The agent has the path.
            Err(error) if error.is("builtins:UnicodeDecodeError") => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Asks the model for pictures what a sticker shows. A sticker that moves has only its emoji.
    pub(super) async fn read_sticker(&self, message: &Message<'a>, event: &Live<'a>) -> Done<()> {
        const CACHE: &str = "gateway.sticker_cache";
        let near = &self.it;
        let get = |name: &str| message.get(&format!("sticker.{name}"));
        let or_empty = |value: Value| if is_true(&value) { value } else { "".into() };
        let (emoji, set) = (or_empty(get("emoji")?), or_empty(get("set_name")?));
        if is_true(&get("is_animated")?) || is_true(&get("is_video")?) {
            let text: Value = near
                .function(
                    &format!("{CACHE}:build_animated_sticker_injection"),
                    [emoji],
                )
                .await?;
            return event.set("text", text).await;
        }
        let build = format!("{CACHE}:build_sticker_injection");
        let id = get("file_unique_id")?;
        let known: Option<Map<String, Value>> = near
            .function(&format!("{CACHE}:get_cached_description"), [&id])
            .await?;
        if let Some(known) = known.filter(|known| !known.is_empty()) {
            let missing = || HermesError::new("builtins:KeyError", "description");
            let about = known.get("description").ok_or_else(missing)?;
            let args = (
                about,
                known.get("emoji").unwrap_or(&emoji),
                known.get("set_name").unwrap_or(&set),
            );
            let text: Value = near.function(&build, args).await?;
            event.set("text", text).await?;
            tracing::info!(
                "[Telegram] Sticker cache hit: {}",
                crate::python::str_of(&id)
            );
            return Ok(());
        }
        let shown = to_text(&emoji).ok_or_else(for_python)?;
        let unknown = if shown.is_empty() {
            "a sticker".into()
        } else {
            format!("a sticker with emoji {shown}")
        };
        let look = async {
            let (_, content) = self.load(&message.live("sticker"), "sticker").await?;
            let path = self.keep("image", &content, ".webp").await?;
            tracing::info!("[Telegram] Analyzing sticker at {path}");
            // Nobody can take the question to the model back.
            near.call::<()>("_accept_update", ()).await?;
            let wish = Object::name(&format!("{CACHE}:STICKER_VISION_PROMPT"));
            let named = json!({"image_url": path, "user_prompt": wish});
            let answer: String = near
                .other("tools.vision_tools:vision_analyze_tool")
                .call_named("", (), named)
                .await?;
            let answer: Map<String, Value> = near.function("json:loads", [answer]).await?;
            if !answer.get("success").is_some_and(is_true) {
                return near
                    .function::<Value>(&build, (&unknown, &emoji, &set))
                    .await;
            }
            let about = answer
                .get("analysis")
                .cloned()
                .unwrap_or_else(|| "a sticker".into());
            let keep = format!("{CACHE}:cache_sticker_description_async");
            near.function::<()>(&keep, (&id, &about, &emoji, &set))
                .await?;
            near.function(&build, (about, &emoji, &set)).await
        };
        let text = match caught(look.await)? {
            Ok(text) => text,
            Err(error) => {
                let error = Problem::new(near, error).await?.safe_text().await;
                tracing::warn!("[Telegram] Sticker analysis error: {error}");
                near.function(&build, (&unknown, &emoji, &set)).await?
            }
        };
        event.set("text", text).await
    }
}

/// A voice, a sound or a video of a message.
pub(super) struct Sound<'a> {
    pub(super) it: Live<'a>,
    pub(super) size: Value,
    /// The name that the person gave the file, or nothing.
    pub(super) name: String,
    /// What the person and the agent read about it.
    pub(super) label: String,
    pub(super) kind: String,
    pub(super) ending: String,
    pub(super) form: String,
}

impl<'a> Sound<'a> {
    pub(super) fn of(message: &Message<'a>, field: &str, texts: [&str; 4]) -> Done<Self> {
        let name = message.get(&format!("{field}.file_name"))?;
        let [label, kind, ending, form] = texts.map(str::to_owned);
        Ok(Self {
            it: message.live(field),
            size: message.get(&format!("{field}.file_size"))?,
            name: name.as_str().unwrap_or_default().to_owned(),
            label,
            kind,
            ending,
            form,
        })
    }
}

/// Says where the file is. The agent does not see it, because the message was not for the bot.
async fn observed_note(copy: &Live<'_>) -> Done<String> {
    let tool = match copy.field::<String>("kind").await?.as_str() {
        "image" => "vision_analyze with this path as image_url",
        "video" => {
            "video_analyze with this path as video_url when that tool is available, otherwise your file tools"
        }
        _ => "your file tools on this path",
    };
    let guide = format!(" (not attached inline; to look at it use {tool})");
    copy.call_named("context_note", (), json!({"guidance": guide}))
        .await
}

fn large_note(label: &str, size: i64, most: i64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the text has one digit after the dot"
    )]
    let size = size as f64 / MIB as f64;
    let most = (most / MIB).max(1);
    format!(
        "[Telegram {label} skipped: file size {size:.1} MB exceeds the {most} MB limit. Ask the user to send a smaller \
         file.]"
    )
}

async fn set_file(event: &Live<'_>, path: &str, form: &str, kind: &str) -> Done<()> {
    let fields = [
        ("media_urls", json!([path])),
        ("media_types", json!([form])),
        ("message_type", kind_of_event(kind)),
    ];
    change(event, fields).await
}

async fn add_text(event: &Live<'_>, note: &str) -> Done<()> {
    let text: Value = event.field("text").await?;
    event
        .set("text", with_note(text.as_str().unwrap_or_default(), note))
        .await
}

/// Adds a note that belongs to this file only. A batch of files keeps each of these notes.
async fn note_for_item(event: &Live<'_>, note: &str) -> Done<()> {
    event
        .function(&format!("{ADAPTER}:add_item_note"), (event, note))
        .await
}

const VIDEOS: [(&str, &str); 5] = [
    (".mp4", "video/mp4"),
    (".mov", "video/quicktime"),
    (".webm", "video/webm"),
    (".mkv", "video/x-matroska"),
    (".avi", "video/x-msvideo"),
];

/// The pictures that Hermes takes as documents.
const PICTURES: [(&str, &str); 4] = [
    (".jpg", "image/jpeg"),
    (".png", "image/png"),
    (".webp", "image/webp"),
    (".gif", "image/gif"),
];

const ALL_PICTURES: [(&str, &str); 8] = [
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".webp", "image/webp"),
    (".gif", "image/gif"),
    (".heic", "image/heic"),
    (".heif", "image/heif"),
    (".avif", "image/avif"),
];

/// The endings of documents, each with the last one that Hermes has for the form.
const DOCUMENTS: [(&str, &str); 15] = [
    (".pdf", "application/pdf"),
    (".md", "text/markdown"),
    (".csv", "text/csv"),
    (".json", "application/json"),
    (".xml", "application/xml"),
    (".yml", "application/yaml"),
    (".toml", "application/toml"),
    (".sh", "text/plain"),
    (".zip", "application/zip"),
    (".doc", "application/msword"),
    (".xls", "application/vnd.ms-excel"),
    (".ppt", "application/vnd.ms-powerpoint"),
    (
        ".docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        ".xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        ".pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
];

/// The endings of files that the agent can read as a text.
const TEXTS: [&str; 76] = [
    ".txt",
    ".md",
    ".markdown",
    ".csv",
    ".tsv",
    ".log",
    ".json",
    ".jsonl",
    ".ndjson",
    ".xml",
    ".yaml",
    ".yml",
    ".toml",
    ".ini",
    ".cfg",
    ".conf",
    ".env",
    ".properties",
    ".html",
    ".htm",
    ".css",
    ".scss",
    ".sass",
    ".less",
    ".py",
    ".pyi",
    ".js",
    ".mjs",
    ".cjs",
    ".ts",
    ".tsx",
    ".jsx",
    ".sh",
    ".bash",
    ".zsh",
    ".fish",
    ".ps1",
    ".bat",
    ".c",
    ".h",
    ".cpp",
    ".cc",
    ".hpp",
    ".cs",
    ".java",
    ".kt",
    ".go",
    ".rs",
    ".rb",
    ".php",
    ".pl",
    ".lua",
    ".r",
    ".jl",
    ".swift",
    ".m",
    ".scala",
    ".clj",
    ".ex",
    ".exs",
    ".erl",
    ".sql",
    ".graphql",
    ".proto",
    ".tf",
    ".hcl",
    ".dockerfile",
    ".makefile",
    ".cmake",
    ".gradle",
    ".rst",
    ".tex",
    ".srt",
    ".vtt",
    ".diff",
    ".patch",
];

fn video_form(ending: &str) -> Option<&'static str> {
    VIDEOS
        .iter()
        .find(|(known, _)| *known == ending)
        .map(|(_, form)| *form)
}

fn picture_form(ending: &str) -> Option<&'static str> {
    ALL_PICTURES
        .iter()
        .find(|(known, _)| *known == ending)
        .map(|(_, form)| *form)
}

fn picture_ending(form: &str) -> Option<&'static str> {
    ALL_PICTURES
        .iter()
        .find(|(_, known)| *known == form)
        .map(|(ending, _)| *ending)
}

fn document_ending(form: &str) -> Option<&'static str> {
    DOCUMENTS
        .iter()
        .find(|(_, known)| *known == form)
        .map(|(ending, _)| *ending)
}

fn is_picture_ending(ending: &str) -> bool {
    picture_form(ending).is_some()
}

/// Whether a document is a picture, by its name or by its form.
pub(super) fn is_picture(name: &str, form: &str) -> bool {
    is_picture_ending(&ending(name)) || form.to_lowercase().starts_with("image/")
}

const FILES: &[&str] = needs!(
    settings!("", "_max_doc_bytes", "config.extra"),
    files!(".msg.")
);
const STICKER: &[&str] = needs!(
    settings!("", "config.extra"),
    fields!(
        ".msg.",
        "sticker",
        "sticker.emoji",
        "sticker.set_name",
        "sticker.is_animated",
        "sticker.is_video",
        "sticker.file_unique_id"
    ),
);

const ANSWERED: &[&str] = fields!(
    ".msg.",
    "reply_to_message",
    "reply_to_message.voice",
    "reply_to_message.from_user.is_bot"
);

/// Takes the file of the message that a person answers into the event.
async fn file_of_answered(call: &Call, adapter: &Adapter<'_>) -> Done<()> {
    let message = Message::new(call, ".msg.");
    if message.get("reply_to_message")?.is_null() {
        return Ok(());
    }
    let is_spoken = !message.get("reply_to_message.voice")?.is_null()
        && !message.has("reply_to_message.from_user.is_bot")?;
    adapter
        .keep_answered(&Live::argument(call, "event"), is_spoken)
        .await
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._append_observed_note` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._attach_cached` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._ext_from_path` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._int_or_zero` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._note_instead_of_media` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._observed_media_source` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._set_cached_media` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._telegram_media_too_large_note` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_media_fetch:fetch_telegram_file",
        |call, what: String, local_root: Option<String>| async {
            let file = Live::argument(call, "source");
            let near = Live::name(call, "builtins:object");
            let root = local_root.filter(|root| !root.is_empty());
            let (found, content) = load(&near, &file, &what, root.as_deref()).await?;
            Ok(Tuple {
                items: (found, content),
            })
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_media_fetch:local_bot_api_path",
        &[],
        |call, file_path: Value, root: String| {
            let path = if is_true(&file_path) {
                to_text(&file_path)?
            } else {
                String::new()
            };
            local_copy(&path, &root).map(|path| HermesPath { path })
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_fetch:is_retryable_fetch_error",
        |call, exc: HermesError| async {
            can_help(&Problem::new(&Live::name(call, "builtins:object"), exc).await?).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_fetch:cache_replied_media",
        needs!(settings!(".adapter.", "_max_doc_bytes"), ANSWERED),
        |call| async { file_of_answered(call, &Adapter::given(call)).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_replied_media",
        needs!(settings!("", "_max_doc_bytes"), ANSWERED),
        |call| async { file_of_answered(call, &Adapter::of(call)).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_group_observe:observed_media_note",
        |call| async { observed_note(&Live::argument(call, "cached")).await }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:is_image_document",
        &[".doc.file_name", ".doc.mime_type"],
        |call| {
            let text = |name: &str| match call.need::<Value>(name).unwrap_or_default() {
                Value::String(text) => Some(text),
                value => (!is_true(&value)).then(String::new),
            };
            is_picture(&text(".doc.file_name")?, &text(".doc.mime_type")?)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._download_observed_media",
        FILES,
        |call, what: String| async {
            let message = Message::new(call, ".msg.");
            Adapter::of(call)
                .copy(&message, &what)
                .await
                .map(Copy::shown)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_observed_media",
        settings!("", "_max_doc_bytes"),
        |call| async {
            let event = Live::argument(call, "event");
            Adapter::of(call)
                .keep_observed(Object::argument("msg"), &event)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._surface_media_cache_failure",
        settings!(""),
        |call, kind: String, exc: HermesError, display_name: Option<String>| async {
            let (message, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            let what = (&*kind, display_name.as_deref());
            Adapter::of(call)
                .tell_failure(&message, &event, what, exc.class_name())
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_av",
        needs!(
            settings!("", "_max_doc_bytes", "config.extra"),
            &[".source.file_size", ".source.file_name"],
        ),
        |call, label: String, kind: String, ext: String, mime: String| async {
            let adapter = Adapter::of(call);
            let name = adapter
                .outside::<Value>(".source.file_name")
                .unwrap_or_default();
            let sound = Sound {
                it: Live::argument(call, "source"),
                size: adapter.outside(".source.file_size").unwrap_or_default(),
                name: name.as_str().unwrap_or_default().to_owned(),
                label,
                kind,
                ending: ext,
                form: mime,
            };
            let (message, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            adapter.keep_sound(&message, &event, &sound).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_document",
        FILES,
        |call| async {
            let (it, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            Adapter::of(call)
                .keep_document(&Message::new(call, ".msg."), &it, &event)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_sticker",
        STICKER,
        |call| async {
            let event = Live::argument(call, "event");
            Adapter::of(call)
                .read_sticker(&Message::new(call, ".msg."), &event)
                .await
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_media_size_allowed",
        &["_max_doc_bytes", ".source.file_size"],
        |call, label: String| {
            let size = call.need::<Value>(".source.file_size").unwrap_or_default();
            let most = call.need::<Value>("_max_doc_bytes").filter(is_true);
            let most = most.map_or(Some(MOST), |most| whole_number(&most))?;
            let note = (bytes(&size) > most).then(|| large_note(&label, bytes(&size), most));
            Tuple {
                items: (note.is_none(), note),
            }
        }
    ),
];
