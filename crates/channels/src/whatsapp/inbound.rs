//! The adapter applies the live profile's second gate after bridge admission.
use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use regex::Regex;
use serde_json::Value;
use tokio::{fs, task::spawn_blocking};
use tracing::warn;

use super::{
    LOG, WhatsAppSettings,
    identity::{broadcast, device_free},
    on, s, strings,
};
use crate::{
    Attachment, ChatKind, FileCache, FileKind, Gateway, MessageEvent, MessageKind, Platform,
    RawMessage, RepliedMessage, SessionSource, WhatsAppMessage,
    file_cache::media_type,
    python,
    rich_sent::SentIndex,
    text::{caption_is_command, inert_references},
};

const OWNER_PREFIX: &str = "[owner reply] ";
const MAX_INLINE: u64 = 100 * 1024;

/// The routed profile's speech service. The service should return `None` when
/// disabled and remember matched transcripts for the subsequent turn.
#[async_trait]
pub trait WhatsAppTranscriber: Send + Sync {
    async fn transcribe(
        &self,
        source: &SessionSource,
        path: &Path,
    ) -> Result<Option<String>, String>;

    fn remember(&self, path: &Path, transcript: &str);
}

#[derive(Clone)]
pub(super) struct Adapter {
    pub(super) settings: Arc<WhatsAppSettings>,
    pub(super) gateway: Arc<dyn Gateway>,
    pub(super) cache: FileCache,
    pub(super) sent: SentIndex,
    pub(super) transcriber: Option<Arc<dyn WhatsAppTranscriber>>,
}

fn classify(data: &Value) -> MessageKind {
    match s(&data["mediaType"]) {
        "location" | "live_location" => MessageKind::Location,
        "sticker" => MessageKind::Sticker,
        _ if !on(&data["hasMedia"]) => MessageKind::Text,
        kind if kind.contains("image") => MessageKind::Photo,
        kind if kind.contains("video") => MessageKind::Video,
        kind if kind.contains("ptt") => MessageKind::Voice,
        kind if kind.contains("audio") => MessageKind::Audio,
        _ => MessageKind::Document,
    }
}

fn media_info(kind: MessageKind, path: &Path) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        MessageKind::Photo => ("image", "image/jpeg"),
        MessageKind::Voice => ("audio", "audio/ogg"),
        MessageKind::Audio => ("audio", "audio/mpeg"),
        MessageKind::Video => ("video", "video/mp4"),
        MessageKind::Document => {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_lowercase();
            (
                "document",
                media_type(FileKind::Document, &format!(".{ext}"))
                    .unwrap_or("application/octet-stream"),
            )
        }
        _ => return None,
    })
}

fn quoted_mime(kind: &str) -> &'static str {
    match kind {
        "image" => "image/jpeg",
        "video" | "gif" => "video/mp4",
        "audio" | "ptt" => "audio/ogg",
        "sticker" => "image/webp",
        _ => "application/octet-stream",
    }
}

fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn source(data: &Value) -> SessionSource {
    let mut from = SessionSource::new(Platform::WhatsApp, s(&data["chatId"]));
    if on(&data["isGroup"]) {
        from.chat_kind = ChatKind::Group;
    }
    from.chat_name = data["chatName"].as_str().map(str::to_owned);
    from.user_id = data["senderId"].as_str().map(str::to_owned);
    from.user_name = data["senderName"].as_str().map(str::to_owned);
    from.message_id = data
        .get("messageId")
        .filter(|v| !v.is_null())
        .map(python::json_str);
    from
}

fn response(data: &Value, ids: &BTreeSet<String>) -> Option<RepliedMessage> {
    let text = nonempty(python::strip(s(&data["quotedText"])));
    if !on(&data["hasQuotedMessage"]) {
        return text.map(|text| RepliedMessage {
            text: Some(text),
            ..Default::default()
        });
    }
    let author = device_free(s(&data["quotedParticipant"]));
    Some(RepliedMessage {
        message_id: data
            .get("quotedMessageId")
            .filter(|v| !v.is_null())
            .map(python::json_str),
        text,
        author_id: nonempty(&author),
        is_own: ids.contains(&author),
        ..Default::default()
    })
}

fn mentions(data: &Value, ids: &BTreeSet<String>) -> bool {
    let body = s(&data["body"]).to_lowercase();
    strings(&data["mentionedIds"]).any(|jid| ids.contains(&device_free(jid)))
        || ids.iter().any(|jid| {
            let bare = jid.split('@').next().unwrap_or_default().to_lowercase();
            !bare.is_empty() && body.contains(&bare)
        })
}

fn clean_mentions(data: &Value, ids: &BTreeSet<String>) -> String {
    let original = s(&data["body"]);
    let mut body = original.to_owned();
    if on(&data["isGroup"]) {
        for id in ids {
            let bare = id.split('@').next().unwrap_or_default();
            if !bare.is_empty()
                && let Ok(pattern) = Regex::new(&format!(r"@{}\b[,:\-]*\s*", regex::escape(bare)))
            {
                body = pattern.replace_all(&body, "").into_owned();
            }
        }
        body = nonempty(python::strip(&body)).unwrap_or_else(|| original.to_owned());
    }
    if matches!(
        s(&data["mediaType"]),
        "contact" | "contacts" | "location" | "live_location"
    ) {
        body = inert_references(&body);
    }
    body
}

#[derive(PartialEq, Eq)]
enum Admission {
    Reject,
    Accept,
    Transcribe,
}

impl Adapter {
    fn matches_pattern(&self, text: &str) -> bool {
        self.settings
            .mentions
            .patterns
            .iter()
            .any(|pattern| pattern.is_match(text).unwrap_or(false))
    }

    async fn admission(&self, data: &Value, ids: &BTreeSet<String>) -> Admission {
        let chat = s(&data["chatId"]);
        if broadcast(chat) {
            return Admission::Reject;
        }
        if !on(&data["isGroup"]) {
            let sender = data["senderId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| s(&data["from"]));
            return if self.settings.direct_allowed(sender).await {
                Admission::Accept
            } else {
                Admission::Reject
            };
        }
        if !self.settings.group_allowed(chat).await {
            return Admission::Reject;
        }
        let rules = &self.settings.mentions;
        let body = python::strip(s(&data["body"]));
        if self.settings.free_response(chat)
            || !self.settings.require_mention()
            || body.starts_with('/')
            || ids.contains(&device_free(s(&data["quotedParticipant"])))
            || mentions(data, ids)
            || self.matches_pattern(s(&data["body"]))
        {
            return Admission::Accept;
        }
        if rules.voice
            && !rules.patterns.is_empty()
            && s(&data["mediaType"]) == "ptt"
            && (body.is_empty() || body.eq_ignore_ascii_case("[ptt received]"))
        {
            return Admission::Transcribe;
        }
        Admission::Reject
    }

    async fn allowed_path(&self, path: &Path) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let cache = self.cache.clone();
        let path = path.to_owned();
        spawn_blocking(move || {
            let Ok(real) = resolve_path(&path) else {
                return false;
            };
            [
                FileKind::Image,
                FileKind::Audio,
                FileKind::Video,
                FileKind::Document,
            ]
            .into_iter()
            .any(|kind| {
                cache
                    .folder(kind)
                    .and_then(|folder| folder.canonicalize())
                    .is_ok_and(|root| real.starts_with(root))
            })
        })
        .await
        .is_ok_and(|ok| ok)
    }

    async fn media(&self, data: &Value, kind: MessageKind) -> Vec<Attachment> {
        let mut files = Vec::new();
        for url in strings(&data["mediaUrls"]) {
            let path = Path::new(url);
            let Some((label, default)) = media_info(kind, path) else {
                files.push(Attachment::new(path, "unknown"));
                continue;
            };
            let mime =
                nonempty(python::strip(s(&data["mime"]))).unwrap_or_else(|| default.to_owned());
            if (url.starts_with("http://") || url.starts_with("https://"))
                && matches!(
                    kind,
                    MessageKind::Photo | MessageKind::Audio | MessageKind::Voice
                )
            {
                let settings = self.gateway.settings();
                let download = if kind == MessageKind::Photo {
                    self.cache.image_from_url(url, ".jpg", &settings).await
                } else {
                    self.cache.audio_from_url(url, ".ogg", &settings).await
                };
                match download {
                    Ok(path) => {
                        println!("[Whatsapp] Cached user {label}: {}", path.display());
                        files.push(Attachment::new(path, mime));
                    }
                    Err(error) => {
                        println!("[Whatsapp] Failed to cache {label}: {error}");
                        files.push(Attachment::new(path, mime));
                    }
                }
            } else if path.is_absolute() {
                if self.allowed_path(path).await {
                    println!("[Whatsapp] Using bridge-cached {label}: {url}");
                    files.push(Attachment::new(path, mime));
                } else {
                    println!("[Whatsapp] Rejected bridge {label} path outside cache dir: {url}");
                }
            } else {
                files.push(Attachment::new(path, "unknown"));
            }
        }
        files
    }

    async fn quoted(&self, data: &Value, reply: Option<&RepliedMessage>) -> Vec<Attachment> {
        if !on(&data["hasQuotedMessage"]) {
            return Vec::new();
        }
        let mut files = Vec::new();
        for name in strings(&data["quotedMediaUrls"]) {
            if self.allowed_path(Path::new(name)).await {
                files.push(Attachment::new(
                    name,
                    quoted_mime(s(&data["quotedMediaType"]).trim()),
                ));
            } else {
                println!("[Whatsapp] Rejected quoted-media path outside cache dir: {name}");
            }
        }
        if files.is_empty()
            && let Some(id) = reply.and_then(|v| v.message_id.as_deref())
        {
            files = self.sent.lookup_media(s(&data["chatId"]), id).await;
        }
        for file in &files {
            println!(
                "[Whatsapp] Attached quoted-reply media: {}",
                file.path.display()
            );
        }
        files
    }

    async fn spoken(
        &self,
        data: &Value,
        from: &SessionSource,
        files: &mut Vec<Attachment>,
    ) -> bool {
        files.retain(|f| f.path.is_absolute());
        if let Some(service) = &self.transcriber
            && self.gateway.is_sender_authorized(
                from.user_id.as_deref().unwrap_or_default(),
                from.chat_kind,
                &from.chat_id,
            ) != Some(false)
        {
            let mut results = Vec::new();
            for file in files.iter() {
                match service.transcribe(from, &file.path).await {
                    Ok(Some(transcript)) => results.push((&file.path, transcript)),
                    Ok(None) => (),
                    Err(error) => {
                        warn!(target: LOG, "Spoken mention check could not transcribe {}: {error}", file.path.display());
                    }
                }
            }
            if results
                .iter()
                .any(|(_, text)| !text.is_empty() && self.matches_pattern(text))
            {
                for (path, transcript) in results {
                    service.remember(path, &transcript);
                }
                return true;
            }
        }
        for file in files {
            if !strings(&data["mediaUrls"]).any(|s| Path::new(s) == file.path)
                && let Err(error) = fs::remove_file(&file.path).await
            {
                warn!(target: LOG, "Failed to remove temporary clip: {error}");
            }
        }
        false
    }

    pub(super) async fn receive(&self, data: Value) -> Option<MessageEvent> {
        let ids: BTreeSet<_> = strings(&data["botIds"])
            .map(device_free)
            .filter(|s| !s.is_empty())
            .collect();
        let admission = self.admission(&data, &ids).await;
        if admission == Admission::Reject {
            return None;
        }
        let mut from = source(&data);
        from.mark_bot(&self.settings.bots);
        let kind = classify(&data);
        let mut files = self.media(&data, kind).await;
        let spoken = admission == Admission::Transcribe;
        if spoken && !self.spoken(&data, &from, &mut files).await {
            return None;
        }
        let mut body = clean_mentions(&data, &ids);
        if kind == MessageKind::Voice
            && !files.is_empty()
            && body.trim().eq_ignore_ascii_case("[ptt received]")
        {
            body.clear();
        }
        let reply = response(&data, &ids);
        let own = files.len();
        files.extend(self.quoted(&data, reply.as_ref()).await);
        let mut inlined = Vec::new();
        if kind == MessageKind::Document && !files.is_empty() && !caption_is_command(&body) {
            inlined.resize(files.len(), Some(false));
            for (index, file) in files[..own].iter().enumerate() {
                if let Some(text) = document_text(&file.path).await {
                    body = if body.is_empty() {
                        text
                    } else {
                        format!("{text}\n\n{body}")
                    };
                    inlined[index] = Some(true);
                }
            }
        }
        let extra = WhatsAppMessage {
            native_type: nonempty(python::strip(s(&data["nativeType"]))),
            native: data
                .get("nativeMetadata")
                .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
                .cloned(),
            from_owner: on(&data["fromOwner"]),
        };
        if extra.from_owner && !body.starts_with(OWNER_PREFIX) {
            body.insert_str(0, OWNER_PREFIX);
        }
        let mut event = MessageEvent::new(from, body, kind, RawMessage::Json(data));
        event.attachments = files;
        event.media_text_inlined = inlined;
        event.reply_to = reply;
        event.reply_expected = spoken.then_some(true);
        event.whatsapp = Some(extra);
        Some(event)
    }
}

/// Python's Path.resolve(strict=False) follows existing symlinks and permits
/// a dangling final component. Never pass a relative path into the reader.
fn resolve_path(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Err(error) if error.kind() == io::ErrorKind::NotFound && !path.is_symlink() => {
            if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
                return Ok(resolve_path(parent)?.join(name));
            }
            Err(error)
        }
        result => result,
    }
}

/// Whether the agent gets the text of this file with the message.
pub(crate) fn is_text_document(path: &Path) -> bool {
    let ext = path.extension().and_then(|ext| ext.to_str());
    ext.is_some_and(|ext| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "txt"
                | "md"
                | "csv"
                | "json"
                | "xml"
                | "yaml"
                | "yml"
                | "log"
                | "py"
                | "js"
                | "ts"
                | "html"
                | "css"
        )
    })
}

/// `path.read_text(encoding="utf-8-sig", errors="replace")`.
pub(crate) fn text_of_document(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

async fn document_text(path: &Path) -> Option<String> {
    if !path.is_absolute() || !is_text_document(path) {
        return None;
    }
    let name = path.file_name()?.to_string_lossy();
    let display = name.splitn(3, '_').nth(2).unwrap_or(&name);
    let read = async {
        let size = fs::metadata(path).await?.len();
        if size > MAX_INLINE {
            println!(
                "[Whatsapp] Skipping text injection for {} ({size} bytes > {MAX_INLINE})",
                path.display()
            );
            return Ok::<_, io::Error>(None);
        }
        let bytes = fs::read(path).await?;
        let content = text_of_document(&bytes);
        println!("[Whatsapp] Injected text content from: {}", path.display());
        Ok(Some(format!("[Content of {display}]:\n{content}")))
    };
    match read.await {
        Ok(content) => content,
        Err(error) => {
            println!("[Whatsapp] Failed to read document text: {error}");
            None
        }
    }
}
