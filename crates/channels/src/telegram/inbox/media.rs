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
    api::{Api, Error, Form, Kind, sanitized},
    control::tr,
    runtime::LOG,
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
    size: Option<u64>,
    mime: String,
    name: String,
    kind: MessageKind,
    label: &'static str,
    key: &'static str,
}

struct Saved {
    file: Attachment,
    kind: MessageKind,
    generic: Option<FileKind>,
    injection: Option<String>,
}

fn cache_error(error: &crate::CacheError) -> (&'static str, String) {
    use std::io::ErrorKind;
    let class = match error {
        crate::CacheError::Io(e) => match e.kind() {
            ErrorKind::PermissionDenied => "PermissionError",
            ErrorKind::NotFound => "FileNotFoundError",
            ErrorKind::AlreadyExists => "FileExistsError",
            ErrorKind::NotADirectory => "NotADirectoryError",
            ErrorKind::IsADirectory => "IsADirectoryError",
            _ => "OSError",
        },
        _ => "ValueError",
    };
    (class, error.to_string())
}

fn suffix(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map_or_else(String::new, |ext| format!(".{}", ext.to_lowercase()))
}

fn append(text: &mut String, note: &str) {
    if note.is_empty() {
        return;
    }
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
            size: value["file_size"].as_u64(),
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

    fn size_text(&self) -> String {
        self.size
            .map_or_else(|| "None".into(), |size| size.to_string())
    }

    fn oversized(&self, limit: u64) -> Option<String> {
        let size = self.size.unwrap_or(0);
        if self.kind == MessageKind::Document && (size == 0 || size > limit) {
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
        if size <= limit || self.kind == MessageKind::Photo {
            return None;
        }
        let mut label = self.label.to_owned();
        if !self.name.is_empty() {
            let _written = write!(label, " '{}'", self.name);
        }
        let size = serde_json::Number::from(size).as_f64().unwrap_or_default() / 1_048_576.;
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
    ) -> Result<Saved, (&'static str, String)> {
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
            file: Attachment::new(path.map_err(|error| cache_error(&error))?, mime),
            kind: self.kind,
            generic: None,
            injection: None,
        })
    }

    fn document_format(&self) -> (String, Option<&'static str>) {
        let original = suffix(&self.name);
        let extra = [
            (".heic", "image/heic"),
            (".heif", "image/heif"),
            (".avif", "image/avif"),
        ];
        let inferred = match self.mime.as_str() {
            "image/jpg" => ".jpg",
            mime => extra
                .iter()
                .find(|(_, ty)| *ty == mime)
                .map(|(ext, _)| *ext)
                .or_else(|| crate::file_cache::document_extension(mime))
                .unwrap_or_default(),
        };
        let ext = if original.is_empty() {
            inferred
        } else {
            &original
        };
        let image_type = |ext: &str| {
            media_type(FileKind::Image, ext)
                .or_else(|| extra.iter().find(|(e, _)| *e == ext).map(|(_, ty)| *ty))
        };
        if self.mime.starts_with("image/") || image_type(ext).is_some() {
            let ext = if image_type(ext).is_some() {
                ext
            } else if image_type(inferred).is_some() {
                inferred
            } else {
                ".jpg"
            };
            return (
                ext.to_owned(),
                Some(image_type(ext).unwrap_or("image/jpeg")),
            );
        }
        (ext.to_owned(), None)
    }

    fn fetch_label(&self) -> &'static str {
        match self.kind {
            MessageKind::Document => {
                let (ext, image) = self.document_format();
                if image.is_some() {
                    "image document"
                } else if media_type(FileKind::Video, &ext).is_some() {
                    "video document"
                } else {
                    "document"
                }
            }
            MessageKind::Audio => "user audio",
            MessageKind::Video => "user video",
            MessageKind::Voice => "user voice",
            _ => self.label,
        }
    }

    fn document(
        &self,
        cache: &FileCache,
        bytes: &[u8],
        command: bool,
    ) -> Result<Saved, (&'static str, String)> {
        let (extension, image) = self.document_format();
        let ext = extension.as_str();
        if let Some(image_type) = image {
            let mime = if self.mime.starts_with("image/") {
                &self.mime
            } else {
                image_type
            };
            let path = cache.save_image(bytes, ext).map_err(|error| {
                let (class, detail) = cache_error(&error);
                (
                    if class == "ValueError" {
                        "ImageUnreadable"
                    } else {
                        class
                    },
                    detail,
                )
            })?;
            return Ok(Saved {
                file: Attachment::new(path, mime),
                kind: MessageKind::Photo,
                generic: None,
                injection: None,
            });
        }
        if let Some(mime) = media_type(FileKind::Video, ext) {
            return Ok(Saved {
                file: Attachment::new(
                    cache
                        .save_video(bytes, ext)
                        .map_err(|error| cache_error(&error))?,
                    mime,
                ),
                kind: MessageKind::Video,
                generic: None,
                injection: None,
            });
        }
        let generated;
        let name = if self.name.is_empty() {
            generated = format!("document{}", if ext.is_empty() { ".bin" } else { ext });
            &generated
        } else {
            &self.name
        };
        let hint = FileHint {
            name,
            media_type: &self.mime,
            kind: None,
        };
        let cached = cache
            .save(bytes, &hint)
            .map_err(|error| cache_error(&error))?
            .ok_or_else(|| ("Unreadable", String::new()))?;
        let kind = if cached.kind == FileKind::Audio {
            MessageKind::Audio
        } else {
            MessageKind::Document
        };
        let inject = !command
            && bytes.len() <= 100 * 1024
            && (self.mime.starts_with("text/")
                || TEXT
                    .split_ascii_whitespace()
                    .any(|item| item == ext.trim_start_matches('.')));
        let injection = if inject && let Ok(body) = std::str::from_utf8(bytes) {
            let name = if self.name.is_empty() {
                format!("document{}", if ext.is_empty() { ".txt" } else { ext })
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
            generic: Some(cached.kind),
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

fn attach_context(
    event: &mut MessageEvent,
    cached: crate::CachedFile,
    replied: bool,
    spoken: bool,
) {
    let kind = cached.kind.as_str();
    let path = cached.path.display();
    let name = &cached.display_name;
    let mut note = if replied {
        format!("[Replied-to {kind} '{name}' saved at: {path}]")
    } else {
        let how = match cached.kind {
            FileKind::Image => "vision_analyze with this path as image_url",
            FileKind::Video => {
                "video_analyze with this path as video_url when that tool is available, otherwise your file tools"
            }
            _ => "your file tools on this path",
        };
        format!("[{kind} '{name}' saved at: {path}] (not attached inline; to look at it use {how})")
    };
    if spoken {
        event.telegram_replied_voice = true;
        note.push_str(
            " [Any transcript quoted above is that replied-to voice note, not this message.]",
        );
    } else {
        event.kind = match cached.kind {
            FileKind::Image => MessageKind::Photo,
            FileKind::Video => MessageKind::Video,
            FileKind::Audio => MessageKind::Audio,
            FileKind::Document => event.kind,
        };
    }
    tracing::info!(target:crate::telegram::runtime::LOG,"[Telegram] Cached {} {kind} at {path}",if replied{"replied-to"}else{"observed group"});
    if !replied {
        event.telegram_observed_media = Some(crate::ObservedMedia {
            kind: cached.kind,
            name: cached.display_name,
            length: note.chars().count(),
        });
    }
    append(&mut event.text, &note);
    event.attachments = vec![Attachment::new(cached.path, cached.media_type)];
    event.media_text_inlined = vec![Some(false)];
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
    ) -> Result<Saved, (&'static str, String)> {
        let (path, bytes) = self
            .fetch_file(file.fetch_label(), api, &file, limit)
            .await
            .map_err(|error| (class(&error), error.text))?;
        let cache = self.cache.clone();
        spawn_blocking(move || file.save(&cache, &path, &bytes, command))
            .await
            .map_err(|error| ("RuntimeError", error.to_string()))?
    }

    async fn fetch_file(
        &self,
        what: &str,
        api: &Api,
        file: &File,
        limit: u64,
    ) -> Result<(String, Vec<u8>), Error> {
        let mut waits = [2, 5].into_iter().enumerate();
        loop {
            match self.download(api, file, limit).await {
                Err(error)
                    if matches!(error.kind, Kind::Uncertain | Kind::Server | Kind::Unsent)
                        && !error.has(&["pool timeout"])
                        && let Some((attempt, wait)) = waits.next() =>
                {
                    tracing::warn!(target:LOG,"[Telegram] {}: fetch failed on attempt {}/3 ({}), retrying in {wait}s", what,attempt+1,sanitized(&error.text,&self.settings.token));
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
        let saved = match self.store_file(api, Arc::new(file), limit, false).await {
            Ok(saved) => saved,
            Err((error, _)) => {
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

    pub async fn context_media(&self, api: &Api, event: &mut MessageEvent, replied: bool) {
        let RawMessage::Json(raw) = &event.raw else {
            return;
        };
        let raw = if replied {
            &raw["reply_to_message"]
        } else {
            raw
        };
        let Some(file) = [
            MessageKind::Photo,
            MessageKind::Video,
            MessageKind::Voice,
            MessageKind::Audio,
            MessageKind::Document,
        ]
        .into_iter()
        .find_map(|kind| File::read(raw, kind)) else {
            return;
        };
        let limit = self.media_limit();
        let prefix = if replied { "Replied-to" } else { "Observed" };
        let what = if replied {
            "replied-to media"
        } else {
            "observed group media"
        };
        if file.size.is_none_or(|size| size == 0 || size > limit) {
            let skip = if replied { ", not cached" } else { "" };
            append(
                &mut event.text,
                &format!(
                    "[{prefix} Telegram attachment too large or unverifiable{skip}. Maximum: {} MB.]",
                    limit / MIB
                ),
            );
            tracing::info!(target:crate::telegram::runtime::LOG,"[Telegram] {} attachment skipped (size={})",if replied{prefix}else{"Observed group"},file.size_text());
            return;
        }
        let spoken = replied && file.kind == MessageKind::Voice && raw["from"]["is_bot"] != true;
        let result = async {
            let (path, bytes) = self
                .fetch_file(what, api, &file, limit)
                .await
                .map_err(|e| e.text)?;
            let cache = self.cache.clone();
            spawn_blocking(move || {
                let (name, media_type, kind) = match file.kind {
                    MessageKind::Photo => ("", "", Some(FileKind::Image)),
                    MessageKind::Video => ("", "video/mp4", Some(FileKind::Video)),
                    MessageKind::Voice => ("voice.ogg", "audio/ogg", Some(FileKind::Audio)),
                    MessageKind::Audio => (file.name.as_str(), "", Some(FileKind::Audio)),
                    _ => (file.name.as_str(), file.mime.as_str(), None),
                };
                let name = if name.is_empty() {
                    path.rsplit('/').next().unwrap_or_default()
                } else {
                    name
                };
                cache.save(
                    &bytes,
                    &FileHint {
                        name,
                        media_type,
                        kind,
                    },
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
        }
        .await;
        let cached = match result {
            Ok(Some(cached)) => cached,
            Ok(None) => {
                if replied {
                    tracing::info!(target:LOG,"[Telegram] Replied-to attachment unreadable, not cached");
                }
                append(
                    &mut event.text,
                    &format!("[{prefix} Telegram attachment could not be read, not cached.]"),
                );
                return;
            }
            Err(error) => {
                tracing::warn!(target:crate::telegram::runtime::LOG,"[Telegram] Failed to cache {what}: {}",sanitized(&error,&self.settings.token));
                if replied {
                    append(
                        &mut event.text,
                        "[Replied-to Telegram attachment could not be downloaded, not cached.]",
                    );
                }
                return;
            }
        };
        attach_context(event, cached, replied, spoken);
    }

    pub async fn attach(&self, api: &Api, event: &mut MessageEvent) {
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
            if file.kind == MessageKind::Document {
                tracing::info!(target:LOG,"[Telegram] Document too large: {} bytes",file.size_text());
            } else {
                tracing::info!(target:LOG,"[Telegram] Skipped oversized user {} (size={})",file.kind.as_str(),file.size_text());
            }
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
                let path = saved.file.path.display();
                match (file.kind, saved.kind) {
                    (MessageKind::Document, MessageKind::Photo) => {
                        tracing::info!(target:LOG,"[Telegram] Cached user image-document at {path}");
                    }
                    (MessageKind::Document, MessageKind::Video) => {
                        tracing::info!(target:LOG,"[Telegram] Cached user video document at {path}");
                    }
                    (_, kind) => {
                        if let Some(cached) = saved.generic {
                            tracing::info!(target:LOG,"[Telegram] Cached user {} at {path} ({})",cached.as_str(),saved.file.media_type);
                            event
                                .media_text_inlined
                                .push(Some(saved.injection.is_some()));
                        } else {
                            tracing::info!(target:LOG,"[Telegram] Cached user {} at {path}",kind.as_str());
                        }
                    }
                }
                if let Some(mut body) = saved.injection {
                    append(&mut body, &event.text);
                    event.text = body;
                }
                event.kind = saved.kind;
                event.attachments.push(saved.file);
            }
            Err(("ImageUnreadable", detail)) => {
                tracing::warn!(target:LOG,"[Telegram] Failed to cache image document: {}",sanitized(&detail,&self.settings.token));
                let display = if file.name.is_empty() {
                    &file.mime
                } else {
                    &file.name
                };
                append(
                    &mut event.text,
                    &format!("Image document '{display}' could not be read as an image."),
                );
            }
            Err(("Unreadable", _)) => append(
                &mut event.text,
                &format!("Document '{}' could not be cached.", file.name),
            ),
            Err((error, detail)) => {
                tracing::warn!(target:LOG,"[Telegram] Failed to cache {}: {}",file.kind.as_str(),sanitized(&detail,&self.settings.token));
                self.media_failure(api, event, &file, error).await;
            }
        }
    }

    async fn media_failure(&self, api: &Api, event: &mut MessageEvent, file: &File, error: &str) {
        let profile = self.gateway.settings_for_source(&event.source);
        let lang = profile.notices.language();
        let named = if file.kind == MessageKind::Document && !file.name.is_empty() {
            tr(lang, "media.named_suffix").replace("{name}", &file.name)
        } else {
            String::new()
        };
        let label = file.label;
        let note = if profile.shows_warnings {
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
            if let Err(cause) = api.call("sendMessage", &form).await {
                tracing::warn!(target:LOG,"[Telegram] Failed to notify user about {label} cache failure: {}",sanitized(&cause.text,&self.settings.token));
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

#[test]
fn hermes_document_formats_use_the_filename_then_mime() {
    let home = tempfile::tempdir().unwrap();
    let cache = FileCache::new(home.path().into(), None, None);
    let file = |name: &str, mime: &str| {
        File::read(
            &json!({"document":{"file_id":"a","file_name":name,"mime_type":mime}}),
            MessageKind::Document,
        )
        .unwrap()
    };
    for (name, mime, ext) in [
        ("image.heif", "", "heif"),
        ("", "image/heic", "heic"),
        ("photo", "IMAGE/AVIF", "avif"),
    ] {
        let file = file(name, mime);
        let saved = file
            .document(&cache, b"\0\0\0\x10ftypavif0000", false)
            .unwrap();
        assert_eq!(saved.kind, MessageKind::Photo);
        assert_eq!(saved.file.path.extension().unwrap(), ext);
        assert!(matches!(
            file.document(&cache, b"invalid", false),
            Err(("ImageUnreadable", _))
        ));
    }
    for (name, mime, label) in [
        ("", "text/csv", "document.csv"),
        ("data", "application/json", "data"),
        ("", "application/xml", "document.xml"),
        ("", "application/yaml", "document.yml"),
        ("", "application/toml", "document.toml"),
    ] {
        let file = file(name, mime);
        let saved = file.document(&cache, b"example", false).unwrap();
        assert_eq!(
            saved.injection.unwrap(),
            format!("[Content of {label}]:\nexample")
        );
        assert!(
            file.document(&cache, b"example", true)
                .unwrap()
                .injection
                .is_none()
        );
    }
}

#[test]
fn telegram_cache_preserves_python_filesystem_exception_classes() {
    use std::io::ErrorKind;
    for (kind, expected) in [
        (ErrorKind::PermissionDenied, "PermissionError"),
        (ErrorKind::NotADirectory, "NotADirectoryError"),
        (ErrorKind::StorageFull, "OSError"),
    ] {
        assert_eq!(cache_error(&crate::CacheError::Io(kind.into())).0, expected);
    }
}
