//! One bounded getFile + download transaction. A failed file never erases
//! its caption. Both the localized retry notice and the event note belong
//! to the profile that admitted the update.
//!
//! Hermes Agent v1.0.8 event text, copyright 2025 Nous Research, MIT
//! (test-kit/HERMES-LICENSE).

mod stickers;

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use tokio::{fs, task::spawn_blocking, time::sleep};

use crate::telegram::{
    Core,
    api::{Api, Error, Form, Kind},
    control::tr,
};
use crate::{
    Attachment, FileCache, FileHint, FileKind, MessageEvent, MessageKind, RawMessage,
    file_cache::media_type, httpx::SizeLimit, python::is_word, text::caption_is_command,
};

const MIB: u64 = 1024 * 1024;
const TEXT: &str = "txt md markdown csv tsv log json jsonl ndjson xml yaml yml toml ini cfg conf env properties html htm css scss sass less py pyi js mjs cjs ts tsx jsx sh bash zsh fish ps1 bat c h cpp cc hpp cs java kt go rs rb php pl lua r jl swift m scala clj ex exs erl sql graphql proto tf hcl dockerfile makefile cmake gradle rst tex srt vtt diff patch";

pub(super) fn attachment(kind: MessageKind) -> bool {
    !matches!(
        kind,
        MessageKind::Text | MessageKind::Command | MessageKind::Location
    )
}

struct File {
    id: String,
    size: u64,
    mime: String,
    name: String,
    kind: MessageKind,
    label: &'static str,
    key: &'static str,
}

struct Saved {
    file: Attachment,
    kind: MessageKind,
    inline: Option<bool>,
    injection: Option<String>,
}

fn suffix(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map_or_else(String::new, |ext| format!(".{}", ext.to_lowercase()))
}

fn append(text: &mut String, note: &str) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(note);
}

impl File {
    fn read(raw: &Value, kind: MessageKind) -> Option<Self> {
        let (value, label, key) = match kind {
            MessageKind::Photo => (raw["photo"].as_array()?.last()?, "photo", "photo"),
            MessageKind::Video if raw["video_note"].is_object() => {
                (&raw["video_note"], "video note", "video")
            }
            MessageKind::Video => (&raw["video"], "video file", "video"),
            MessageKind::Voice => (&raw["voice"], "voice message", "voice"),
            MessageKind::Audio => (&raw["audio"], "audio file", "audio"),
            MessageKind::Document => (&raw["document"], "attachment", "attachment"),
            MessageKind::Sticker => (&raw["sticker"], "sticker", "attachment"),
            _ => return None,
        };
        Some(Self {
            id: value["file_id"].as_str()?.to_owned(),
            size: value["file_size"].as_u64().unwrap_or(0),
            mime: value["mime_type"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase(),
            name: value["file_name"].as_str().unwrap_or_default().to_owned(),
            kind,
            label,
            key,
        })
    }

    fn oversized(&self, limit: u64) -> Option<String> {
        if self.kind == MessageKind::Document && (self.size == 0 || self.size > limit) {
            let display = if !self.name.is_empty() {
                self.name.as_str()
            } else if !self.mime.is_empty() {
                self.mime.as_str()
            } else {
                "unknown"
            };
            return Some(format!(
                "Document '{display}' is too large or its size could not be verified. Maximum: {} MB.",
                limit / MIB
            ));
        }
        if self.size <= limit || self.kind == MessageKind::Photo {
            return None;
        }
        let mut label = self.label.to_owned();
        if !self.name.is_empty() {
            let _written = write!(label, " '{}'", self.name);
        }
        let size = serde_json::Number::from(self.size)
            .as_f64()
            .unwrap_or_default()
            / 1_048_576.;
        Some(format!(
            "[Telegram {label} skipped: file size {size:.1} MB exceeds the {} MB limit. Ask the user to send a smaller file.]",
            limit / MIB
        ))
    }

    fn save(
        &self,
        cache: &FileCache,
        path: &str,
        bytes: &[u8],
        command: bool,
    ) -> Result<Saved, &'static str> {
        let ext = suffix(path);
        let (path, mime) = match self.kind {
            MessageKind::Photo => {
                let ext = if matches!(ext.as_str(), ".png" | ".webp" | ".gif" | ".jpeg" | ".jpg") {
                    ext.as_str()
                } else {
                    ".jpg"
                };
                (cache.save_image(bytes, ext), format!("image/{}", &ext[1..]))
            }
            MessageKind::Video => {
                let ext = if media_type(FileKind::Video, &ext).is_some() {
                    ext.as_str()
                } else {
                    ".mp4"
                };
                (
                    cache.save_video(bytes, ext),
                    media_type(FileKind::Video, ext)
                        .unwrap_or("video/mp4")
                        .to_owned(),
                )
            }
            MessageKind::Voice => (cache.save_audio(bytes, ".ogg"), "audio/ogg".to_owned()),
            MessageKind::Audio => (cache.save_audio(bytes, ".mp3"), "audio/mp3".to_owned()),
            _ => return self.document(cache, bytes, command),
        };
        Ok(Saved {
            file: Attachment::new(path.map_err(|_| "ValueError")?, mime),
            kind: self.kind,
            inline: None,
            injection: None,
        })
    }

    fn document(
        &self,
        cache: &FileCache,
        bytes: &[u8],
        command: bool,
    ) -> Result<Saved, &'static str> {
        let ext = suffix(&self.name);
        let kind = if self.mime.starts_with("image/")
            || matches!(ext.as_str(), ".jpg" | ".jpeg" | ".png" | ".webp" | ".gif")
        {
            Some(FileKind::Image)
        } else {
            None
        };
        let hint = FileHint {
            name: &self.name,
            media_type: &self.mime,
            kind,
        };
        let cached = cache
            .save(bytes, &hint)
            .map_err(|_| "ValueError")?
            .ok_or("Unreadable")?;
        let kind = match cached.kind {
            FileKind::Image => MessageKind::Photo,
            FileKind::Audio => MessageKind::Audio,
            FileKind::Video => MessageKind::Video,
            FileKind::Document => MessageKind::Document,
        };
        let can_inline = matches!(kind, MessageKind::Document | MessageKind::Audio);
        let inject = can_inline
            && !command
            && bytes.len() <= 100 * 1024
            && (self.mime.starts_with("text/")
                || TEXT
                    .split_ascii_whitespace()
                    .any(|item| item == ext.trim_start_matches('.')));
        let injection = if inject && let Ok(body) = std::str::from_utf8(bytes) {
            let name = if self.name.is_empty() {
                "document.txt".to_owned()
            } else {
                self.name
                    .chars()
                    .map(|c| {
                        if is_word(c) || matches!(c, '.' | '-' | ' ') {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect()
            };
            Some(format!("[Content of {name}]:\n{body}"))
        } else {
            None
        };
        Ok(Saved {
            file: Attachment::new(cached.path, cached.media_type),
            kind,
            inline: can_inline.then_some(injection.is_some()),
            injection,
        })
    }
}

async fn mounted(root: &Path, path: &str) -> Option<PathBuf> {
    let path = percent_decode_str(path)
        .decode_utf8()
        .ok()?
        .replace('\\', "/");
    let parts = path
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if parts.contains(&"..") {
        return None;
    }
    let token = parts.iter().position(|part| {
        part.split_once(':').is_some_and(|(id, key)| {
            !id.is_empty()
                && !key.is_empty()
                && id.bytes().all(|c| c.is_ascii_digit())
                && key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
    })?;
    if token + 1 >= parts.len() {
        return None;
    }
    let base = fs::canonicalize(root).await.ok()?;
    for start in [token, token + 1] {
        let candidate = base.join(parts[start..].join("/"));
        if let Ok(file) = fs::canonicalize(candidate).await
            && file.starts_with(&base)
            && fs::metadata(&file).await.is_ok_and(|m| m.is_file())
        {
            return Some(file);
        }
    }
    None
}

fn class(error: &Error) -> &'static str {
    match error.kind {
        Kind::BadRequest => "BadRequest",
        Kind::InvalidToken => "InvalidToken",
        Kind::Forbidden => "Forbidden",
        Kind::Flood(_) => "RetryAfter",
        _ if error.has(&["timed out"]) => "TimedOut",
        Kind::Local => "RuntimeError",
        _ => "NetworkError",
    }
}

impl Core {
    async fn download(
        &self,
        api: &Api,
        file: &File,
        limit: u64,
    ) -> Result<(String, Vec<u8>), Error> {
        let mut form = Form::new();
        form.set("file_id", &file.id);
        let answer = api.call("getFile", &form).await?;
        let path = answer["file_path"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::local("File path unavailable"))?;
        let bytes = if let Some(root) = &self.settings.network.local_root
            && let Some(candidate) = mounted(root, path).await
        {
            if fs::metadata(&candidate)
                .await
                .is_ok_and(|m| m.len() > limit)
            {
                return Err(Error::local("File too large"));
            }
            fs::read(candidate)
                .await
                .map_err(|_| Error::local("Cannot read mounted Telegram file"))?
        } else {
            api.download(
                path,
                SizeLimit {
                    media: file.label,
                    bytes: limit,
                },
            )
            .await?
        };
        Ok((path.to_owned(), bytes))
    }

    async fn store_file(
        &self,
        api: &Api,
        file: Arc<File>,
        limit: u64,
        command: bool,
    ) -> Result<Saved, &'static str> {
        let (path, bytes) = self
            .fetch_file(api, &file, limit)
            .await
            .map_err(|error| class(&error))?;
        let cache = self.cache.clone();
        spawn_blocking(move || file.save(&cache, &path, &bytes, command))
            .await
            .map_err(|_| "RuntimeError")?
    }

    async fn fetch_file(
        &self,
        api: &Api,
        file: &File,
        limit: u64,
    ) -> Result<(String, Vec<u8>), Error> {
        let mut waits = [2, 5].into_iter();
        loop {
            match self.download(api, file, limit).await {
                Err(error)
                    if matches!(error.kind, Kind::Uncertain | Kind::Server | Kind::Unsent)
                        && !error.has(&["pool timeout"])
                        && let Some(wait) = waits.next() =>
                {
                    sleep(Duration::from_secs(wait)).await;
                }
                result => return result,
            }
        }
    }

    pub(super) async fn spoken(
        &self,
        api: &Api,
        event: &mut MessageEvent,
        gates: &crate::telegram::settings::Gates,
    ) -> bool {
        let RawMessage::Json(raw) = &event.raw else {
            return false;
        };
        let Some(file) = File::read(raw, MessageKind::Voice) else {
            return false;
        };
        let limit = self.media_limit();
        let allow_bots = gates.senders.allow_bots;
        if file.oversized(limit).is_some()
            || event.user_id.as_deref().is_some_and(|user| {
                self.gateway.telegram_authorized(
                    user,
                    event.source.chat_kind,
                    &event.source.chat_id,
                    event.source.is_bot,
                    event.source.thread_id.as_deref(),
                    allow_bots,
                ) == Some(false)
            })
        {
            return false;
        }
        let saved = match self.download(api, &file, limit).await {
            Ok((path, bytes)) => {
                let cache = self.cache.clone();
                spawn_blocking(move || file.save(&cache, &path, &bytes, false))
                    .await
                    .unwrap_or(Err("RuntimeError"))
            }
            Err(error) => Err(class(&error)),
        };
        let saved = match saved {
            Ok(saved) => saved,
            Err(error) => {
                tracing::warn!(target:crate::telegram::runtime::LOG,"[Telegram] Could not fetch group voice note for spoken mention check ({error})");
                return false;
            }
        };
        let matched = self
            .gateway
            .transcribe_telegram_voice(&event.source, &saved.file.path)
            .await
            .is_some_and(|text| gates.matches_mention(&text));
        tracing::info!(target:crate::telegram::runtime::LOG,"[Telegram] Group voice note {}: spoken wake word {}",raw["message_id"],if matched{"matched"}else{"not found"});
        if matched {
            event.attachments.push(saved.file);
        } else {
            let _removed = fs::remove_file(saved.file.path).await;
        }
        matched
    }

    fn media_limit(&self) -> u64 {
        if self.settings.network.base.is_some() {
            2048 * MIB
        } else {
            20 * MIB
        }
    }

    pub async fn attach(&self, api: &Api, event: &mut MessageEvent, observe: bool) {
        let RawMessage::Json(raw) = &event.raw else {
            return;
        };
        let limit = self.media_limit();
        if event.kind == MessageKind::Sticker {
            let text = self.sticker(api, raw, limit).await;
            if event.source.shared_session {
                event.text.push_str(&text);
            } else {
                event.text = text;
            }
            return;
        }
        let Some(file) = File::read(raw, event.kind) else {
            return;
        };
        if let Some(note) = file.oversized(limit) {
            append(&mut event.text, &note);
            return;
        }
        let file = Arc::new(file);
        match self
            .store_file(
                api,
                Arc::clone(&file),
                limit,
                caption_is_command(&event.text),
            )
            .await
        {
            Ok(saved) => {
                if let Some(mut body) = saved.injection {
                    append(&mut body, &event.text);
                    event.text = body;
                }
                if let Some(value) = saved.inline {
                    event.media_text_inlined.push(Some(value));
                }
                event.kind = saved.kind;
                event.attachments.push(saved.file);
            }
            Err("Unreadable") => append(
                &mut event.text,
                &format!("Document '{}' could not be cached.", file.name),
            ),
            Err(error) => self.media_failure(api, event, &file, error, observe).await,
        }
    }

    async fn media_failure(
        &self,
        api: &Api,
        event: &mut MessageEvent,
        file: &File,
        error: &str,
        observe: bool,
    ) {
        let profile = self.gateway.settings_for_source(&event.source);
        let lang = profile.notices.language();
        let named = if file.kind == MessageKind::Document && !file.name.is_empty() {
            tr(lang, "media.named_suffix").replace("{name}", &file.name)
        } else {
            String::new()
        };
        let label = file.label;
        let note = if !observe && profile.shows_warnings {
            let notice = tr(lang, "media.download_failed")
                .replace("{kind}", tr(lang, &format!("media.kind_{}", file.key)))
                .replace("{name}", &named)
                .replace("{error}", error);
            let mut form = Form::chat(&event.source.chat_id);
            form.set("text", notice);
            if let Some(topic) = event.source.thread_id.as_deref().filter(|&id| id != "1") {
                form.set("message_thread_id", topic);
            }
            if event.source.chat_kind != crate::ChatKind::Direct
                && let Ok(id) = event.message_id.parse::<i64>()
            {
                form.set_json("reply_parameters", &json!({"message_id":id}));
            }
            if api.call("sendMessage", &form).await.is_err() {
                tracing::warn!("Failed to notify user about {label} cache failure");
            }
            format!(
                "[The user attempted to send a {label}{named} but it could not be downloaded ({error}); they have been asked to retry.]"
            )
        } else {
            format!("[The user attempted to send a {label}{named} but it could not be downloaded.]")
        };
        append(&mut event.text, &note);
    }
}
