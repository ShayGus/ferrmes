//! Native Telegram media and album uploads. Deferred retries own their
//! bytes so the source can be removed as soon as the caller returns.

use std::{path::Path, process::Stdio, sync::Arc, time::Duration};

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use tokio::{
    fs,
    process::Command,
    time::{Instant, sleep, sleep_until, timeout},
};

use crate::telegram::{
    Core,
    api::{Api, Error, Form, Kind, Upload, is_private},
    control::tr,
    flood, markdown,
    route::Route,
};
use crate::{Image, Recipient, SendError, SendResult, Sent, text::first_characters};
use tracing::{error, info, warn};

use super::{MARKDOWN, Outbound, message_id};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::telegram) enum Media {
    Photo,
    Animation,
    Document,
    Video,
    Voice,
    Audio,
}

impl Media {
    fn fields(self) -> (&'static str, &'static str) {
        match self {
            Self::Photo => ("sendPhoto", "photo"),
            Self::Animation => ("sendAnimation", "animation"),
            Self::Document => ("sendDocument", "document"),
            Self::Video => ("sendVideo", "video"),
            Self::Voice => ("sendVoice", "voice"),
            Self::Audio => ("sendAudio", "audio"),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Photo | Self::Animation => "Image",
            Self::Document => "File",
            Self::Video => "Video",
            Self::Voice | Self::Audio => "Audio",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::telegram) enum ImageStep {
    Animation,
    Url,
    Upload,
}

impl ImageStep {
    fn label(self) -> &'static str {
        match self {
            Self::Animation => "animation",
            Self::Url => "URL photo",
            Self::Upload => "uploaded photo",
        }
    }
}

fn filename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_owned()
}

fn missing(label: &str, path: &str) -> SendError {
    let mut text = format!("{label} file not found: {path}");
    if ["/workspace/", "/output/", "/outputs/"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        text.push_str(" (path may only exist inside the Docker sandbox. Bind-mount a host directory and emit the host-visible path in MEDIA: for gateway file delivery.)");
    }
    SendError::new(text)
}

fn upload(name: &str, filename: String, bytes: Vec<u8>) -> Upload {
    Upload {
        disk: true,
        name: name.to_owned(),
        filename,
        bytes,
    }
}

async fn voice(path: &str) -> Option<(tempfile::TempPath, Vec<u8>)> {
    // Retain the actual Opus file for the duration probe, including ffprobe's
    // seekable input fallback. The source may have longer non-audio streams.
    let encoded = tokio::task::spawn_blocking(|| {
        tempfile::Builder::new()
            .prefix("voice_transcode_")
            .suffix(".ogg")
            .tempfile()
    })
    .await
    .ok()?
    .ok()?
    .into_temp_path();
    let output_path = encoded.to_str()?;
    let output = Command::new("ffmpeg")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .args([
            "-v",
            "error",
            "-y",
            "-threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
            path,
            "-acodec",
            "libopus",
            "-ac",
            "1",
            "-b:a",
            "32k",
            "-vbr",
            "on",
            "-application",
            "voip",
            "-compression_level",
            "10",
            "-threads",
            "1",
            "-f",
            "ogg",
            output_path,
        ])
        .output();
    match timeout(Duration::from_secs(60), output).await {
        Ok(Ok(result)) if result.status.success() => {
            let bytes = fs::read(&encoded).await.ok()?;
            return (!bytes.is_empty()).then_some((encoded, bytes));
        }
        Ok(Ok(result)) => {
            warn!(target:"gateway.platforms.base","ffmpeg Ogg/Opus transcode of {path} failed (returncode={}): {}",result.status.code().unwrap_or(-1), first_characters(&String::from_utf8_lossy(&result.stderr),500));
        }
        Ok(Err(err)) if err.kind() == std::io::ErrorKind::NotFound => {}
        _ => warn!(target:"gateway.platforms.base","voice transcode to Ogg/Opus failed for {path}"),
    }
    None
}

async fn audio_upload(
    path: &str,
    requested: Media,
    bytes: &mut Vec<u8>,
    filename: &mut String,
) -> (Media, Option<tempfile::TempPath>) {
    let ext = path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    if matches!(ext.as_deref(), Some("ogg" | "opus")) {
        return (Media::Voice, None);
    }
    if requested == Media::Voice {
        if let Some((encoded, data)) = voice(path).await {
            *bytes = data;
            *filename = format!("voice_transcode_{:08x}.ogg", rand::random::<u32>());
            return (Media::Voice, Some(encoded));
        }
        warn!(target:crate::telegram::runtime::LOG,"[Telegram] voice transcode unavailable for {} — sending original format (install ffmpeg for voice bubbles)",Path::new(path).file_name().unwrap_or_default().to_string_lossy());
    }
    let method = if matches!(ext.as_deref(), Some("mp3" | "m4a")) {
        Media::Audio
    } else {
        Media::Document
    };
    (method, None)
}

fn media_retry_delay(
    method: &str,
    label: Option<&str>,
    attempts: usize,
    err: &Error,
) -> Option<Duration> {
    let wait = super::send_delay(attempts).filter(|_| {
        err.kind == Kind::Server || method != "sendMediaGroup" && err.kind == Kind::Unsent
    })?;
    if method == "sendMediaGroup" {
        warn!(
            "[Telegram] Telegram 5xx on media group (attempt {}/3), resending it in {:.1}s: {}",
            attempts + 1,
            wait.as_secs_f64(),
            err.text
        );
    } else {
        let what = label.unwrap_or("media upload");
        warn!(
            "[Telegram] {what} not sent (attempt {}/3), retrying in {}s: {}",
            attempts + 1,
            wait.as_secs(),
            err.text
        );
    }
    Some(wait)
}

/// Own the encoded form and its bytes. The caller may delete the source
/// as soon as the first refusal is returned.
struct Deferred {
    to: Recipient,
    method: &'static str,
    form: Form,
    caption: Option<String>,
    display_name: Option<String>,
}

impl Outbound {
    fn media_form(
        &self,
        to: &Recipient,
        kind: Media,
        caption: Option<&str>,
        url: Option<&str>,
    ) -> Result<Form, SendError> {
        let mut form = Form::chat(&to.chat_id);
        if let Some(url) = url {
            form.set(kind.fields().1, url);
        }
        let caption = caption.filter(|s| !s.is_empty());
        let formatted = caption
            .filter(|_| matches!(kind, Media::Voice | Media::Audio))
            .map(markdown::format)
            .filter(|s| s.encode_utf16().count() <= 1024);
        if let Some(text) = formatted.as_deref().or(caption) {
            form.set("caption", first_characters(text, 1024));
        }
        self.options.silence(&mut form, to);
        let route = Route::media(to, &self.options)?;
        route.address(&mut form);
        if formatted.is_some() {
            form.set("parse_mode", MARKDOWN);
        }
        route.reply(&mut form);
        Ok(form)
    }

    async fn native(
        &self,
        api: &Api,
        to: &Recipient,
        method: &str,
        form: &mut Form,
        caption: Option<&str>,
        label: Option<&str>,
    ) -> Result<Value, Error> {
        let standalone = label.is_none();
        let chat = to.chat_id.as_str();
        let mut attempts = 0;
        let mut retried = false;
        loop {
            let err = match api.post(method, form, standalone).await {
                Ok(value) => return Ok(value),
                Err(err) => err,
            };
            let has = |field: &str| form.fields.iter().any(|(k, _)| k == field);
            if standalone
                && !retried
                && err.thread_not_found()
                && let Some((_, thread)) = form
                    .fields
                    .iter()
                    .find(|(key, _)| key == "message_thread_id")
                && !to
                    .telegram
                    .as_ref()
                    .is_some_and(|v| v.dm_topic_created_for_send)
            {
                warn!(
                    "Thread {thread} not found for media send, retrying without message_thread_id"
                );
                form.fields.retain(|(key, _)| key != "message_thread_id");
                attempts = 0;
                retried = true;
                continue;
            }
            let bad_caption = if standalone {
                !retried
                    && matches!(err.kind, Kind::BadRequest | Kind::Local)
                    && err.has(&["parse", "caption"])
            } else {
                err.bad_format()
            };
            if bad_caption && has("parse_mode") {
                if standalone {
                    warn!(
                        "Caption parse failed for media send, retrying plain: {}",
                        err.text
                    );
                    attempts = 0;
                    retried = true;
                }
                form.fields.retain(|(key, _)| key != "parse_mode");
                if let Some((_, text)) = form.fields.iter_mut().find(|(key, _)| key == "caption") {
                    first_characters(caption.unwrap_or_default(), 1024).clone_into(text);
                }
                continue;
            }
            if !standalone
                && to
                    .telegram
                    .as_ref()
                    .is_some_and(|v| v.dm_topic_reply_fallback)
                && err.missing_anchor()
                && has("reply_parameters")
            {
                form.fields.retain(|(key, _)| key != "reply_parameters");
                continue;
            }
            if !standalone
                && method != "sendMediaGroup"
                && err.topic_gone(chat)
                && is_private(chat)
                && !to
                    .telegram
                    .as_ref()
                    .is_some_and(|route| route.dm_topic_created_for_send)
                && (has("message_thread_id") || has("direct_messages_topic_id"))
            {
                if has("message_thread_id") && !retried {
                    retried = true;
                    continue;
                }
                self.prune(to, true);
                form.fields.retain(|(key, _)| {
                    !(matches!(
                        key.as_str(),
                        "message_thread_id" | "direct_messages_topic_id"
                    ) || key == "reply_parameters" && is_private(chat))
                });
                continue;
            }
            let Some(wait) = media_retry_delay(method, label, attempts, &err) else {
                return Err(err);
            };
            sleep(wait).await;
            attempts += 1;
        }
    }

    /// Long message uploads run under the text lane's existing peer lock.
    pub(super) async fn as_document(&self, api: &Api, to: &Recipient, text: &str) -> Option<Sent> {
        let parts = reply_parts(text, 45 * 1024 * 1024);
        let stem = format!("reply-{:08x}", rand::random::<u32>());
        let mut landed = super::Landed::default();
        let mut target = to.clone();
        let caption = tr(
            self.gateway.settings().notices.language(),
            "response_as_file",
        );
        for (index, part) in parts.iter().enumerate() {
            let filename = if parts.len() == 1 {
                format!("{stem}.md")
            } else {
                format!("{stem}-{}.md", index + 1)
            };
            let caption = (index == 0).then_some(caption);
            let mut form = self
                .media_form(&target, Media::Document, caption, None)
                .ok()?;
            form.files.push(Upload {
                disk: false,
                ..upload("document", filename.clone(), part.as_bytes().to_vec())
            });
            let mut answer = self
                .native(
                    api,
                    &target,
                    "sendDocument",
                    &mut form,
                    caption,
                    Some("document"),
                )
                .await;
            if let Err(Error {
                kind: Kind::Flood(wait),
                ..
            }) = &answer
                && *wait <= flood::INLINE
            {
                sleep(*wait).await;
                answer = self
                    .native(
                        api,
                        &target,
                        "sendDocument",
                        &mut form,
                        caption,
                        Some("document"),
                    )
                    .await;
            }
            let id=answer.and_then(|message|message_id(&message,"sendDocument")).inspect_err(|error|{
                warn!(target:"gateway.platforms.helpers","Long reply file {filename} was not confirmed delivered: {}",error.text);
            }).ok()?;
            landed.ids.push(id);
            target.reply_to = None;
        }
        Some(Sent {
            raw_response: Some(Box::new(
                json!({"message_ids":landed.ids,"sent_as_file":true}),
            )),
            ..landed.sent()
        })
    }

    async fn transmit(
        self: &Arc<Self>,
        api: &Arc<Api>,
        to: &Recipient,
        method: &'static str,
        mut form: Form,
        caption: Option<&str>,
        display_name: Option<&str>,
    ) -> SendResult {
        let chat = to.chat_id.as_str();
        let label = method.trim_start_matches("send").to_ascii_lowercase();
        let what = media_label(&label, &form);
        let mut stage = Stage::Initial;
        loop {
            let err = match self
                .upload_once(api, to, (method, &label), &mut form, caption, stage)
                .await
            {
                Ok(value) => {
                    return message_id(&value, method)
                        .map(Sent::new)
                        .map_err(|e| e.delivery(chat));
                }
                Err(err) => err,
            };
            let Kind::Flood(wait) = err.kind else {
                if err.kind == Kind::Uncertain {
                    unconfirmed(&what, &err.text);
                }
                return Err(err.delivery(chat));
            };
            if stage.retry_inline(wait, &what, &err.text).await {
                continue;
            }
            let upload = Deferred {
                to: to.clone(),
                method,
                form,
                caption: caption.map(str::to_owned),
                display_name: display_name.map(str::to_owned),
            };
            let output = Arc::clone(self);
            let client = Arc::clone(api);
            let start = Instant::now();
            api.spawn(async move {
                if let Some(deadline) = start.checked_add(wait) {
                    sleep_until(deadline).await;
                }
                output.deferred(&client, upload).await;
            });
            return Err(deferred_error(wait));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::telegram) enum Stage {
    Initial,
    Inline,
    Deferred,
}

const KNOWN_WINDOW: &str = "Telegram flood window open";

impl Stage {
    async fn retry_inline(&mut self, wait: Duration, what: &str, reason: &str) -> bool {
        if *self == Self::Initial && wait <= flood::INLINE && reason != KNOWN_WINDOW {
            warn!(
                "[Telegram] Telegram flood control on {what}, retrying in {:.1}s",
                wait.as_secs_f64()
            );
            *self = Self::Inline;
            sleep(wait).await;
            return true;
        }
        warn!(
            "[Telegram] Telegram flood control on {what}; re-uploading natively in {:.0}s",
            wait.as_secs_f64()
        );
        false
    }
}

fn deferred_error(wait: Duration) -> SendError {
    SendError {
        raw_response: Some(Box::new(
            json!({"failure_notice_sent":true,"deferred_upload":true}),
        )),
        ..flood::refused(wait, false)
    }
}

fn media_label(key: &str, form: &Form) -> String {
    form.files
        .first()
        .map_or_else(|| key.to_owned(), |file| format!("{key} {}", file.filename))
}

fn unconfirmed(what: &str, reason: &str) {
    warn!("[Telegram] {what} unconfirmed (it may already be in the chat, not resending): {reason}");
}

fn media_refused(method: &str, path: &str, reason: &str) {
    if method == "sendPhoto" {
        if reason
            .to_ascii_lowercase()
            .contains("photo_invalid_dimensions")
        {
            info!(
                "[Telegram] Image dimensions exceed Telegram photo limits, sending as document: {path}"
            );
        } else {
            warn!(
                "[Telegram] Failed to send Telegram local image as photo, trying document fallback: {reason}"
            );
        }
    } else {
        warn!(
            "[Telegram] Failed to send {}: {reason}",
            method.trim_start_matches("send").to_ascii_lowercase()
        );
    }
}

fn reply_parts(mut text: &str, limit: usize) -> Vec<&str> {
    let mut out = Vec::new();
    while text.len() > limit {
        let boundary = text.floor_char_boundary(limit);
        let cut = text[..boundary]
            .rfind('\n')
            .map(|n| n + 1)
            .filter(|&n| n >= limit / 2)
            .unwrap_or(boundary);
        out.push(&text[..cut]);
        text = &text[cut..];
    }
    if !text.is_empty() || out.is_empty() {
        out.push(text);
    }
    out
}

impl Outbound {
    async fn fallback_media(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        kind: Media,
        name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        let settings = self.gateway.settings();
        let words = settings.notices;
        let label = match kind {
            Media::Photo | Media::Animation => &words.image,
            Media::Document => &words.file,
            Media::Video => &words.video,
            Media::Voice | Media::Audio => &words.audio,
        };
        let notice = words.media_failed(label, name);
        let caption = caption.filter(|s| !s.is_empty());
        if settings.shows_warnings {
            let body = caption.map_or_else(|| notice.clone(), |text| format!("{text}\n{notice}"));
            return self.send(api, to, &body).await;
        }
        if let Some(caption) = caption
            && let Err(err) = self.send(api, to, caption).await
            && err.is_final
        {
            return Err(err);
        }
        Err(SendError::new(notice))
    }

    /// Re-check a sibling's flood window under the same per-chat lock as
    /// the upload. Waiting for a window never spends a network attempt.
    async fn upload_once(
        &self,
        api: &Api,
        to: &Recipient,
        (method, label): (&str, &str),
        form: &mut Form,
        caption: Option<&str>,
        stage: Stage,
    ) -> Result<Value, Error> {
        let peer = self.traffic.chat(&to.chat_id);
        let mut waits = 0;
        loop {
            let guard = peer.lock().await;
            if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
                drop(guard);
                if stage == Stage::Initial
                    || waits == 3
                    || stage == Stage::Inline && wait > flood::INLINE
                {
                    if stage == Stage::Deferred {
                        sleep(wait).await;
                    }
                    return Err(Error::new(Kind::Flood(wait), KNOWN_WINDOW));
                }
                waits += 1;
                sleep(wait).await;
                continue;
            }
            let result = self
                .native(api, to, method, form, caption, Some(label))
                .await;
            if let Err(Error {
                kind: Kind::Flood(wait),
                ..
            }) = &result
            {
                self.traffic.flood(&to.chat_id, *wait).await;
                drop(guard);
                if stage == Stage::Deferred {
                    sleep(*wait).await;
                }
            }
            return result;
        }
    }

    async fn deferred(&self, api: &Arc<Api>, mut upload: Deferred) {
        let kind = loop {
            let label = upload
                .method
                .trim_start_matches("send")
                .to_ascii_lowercase();
            let what = media_label(&label, &upload.form);
            match self
                .upload_once(
                    api,
                    &upload.to,
                    (upload.method, &label),
                    &mut upload.form,
                    upload.caption.as_deref(),
                    Stage::Deferred,
                )
                .await
            {
                Ok(_) => {
                    info!("[Telegram] Deferred upload of {what}: delivered");
                    return;
                }
                Err(err) if err.kind == Kind::Uncertain => {
                    unconfirmed(&what, &err.text);
                    return;
                }
                Err(err) => media_refused(
                    upload.method,
                    upload.display_name.as_deref().unwrap_or_default(),
                    &err.text,
                ),
            }
            if upload.method == "sendPhoto"
                && let Some(name) = &upload.display_name
                && let Some(file) = upload.form.files.first_mut()
            {
                upload.method = "sendDocument";
                "document".clone_into(&mut file.name);
                file.filename.clone_from(name);
                continue;
            }
            match upload.method {
                "sendVoice" | "sendAudio" => break Media::Audio,
                "sendVideo" => break Media::Video,
                "sendDocument" => break Media::Document,
                _ => break Media::Photo,
            }
        };
        for waits in 0..=4 {
            let result = self
                .fallback_media(
                    api,
                    &upload.to,
                    kind,
                    upload.display_name.as_deref(),
                    upload.caption.as_deref(),
                )
                .await;
            let Some(wait) = result.err().and_then(|error| error.retry_after) else {
                return;
            };
            if waits < 4 {
                sleep(wait).await;
            }
        }
        tracing::warn!("Telegram failure notice blocked by repeated flood windows");
    }
}

impl Core {
    pub async fn standalone_file(
        &self,
        api: &Api,
        to: &Recipient,
        path: &str,
        kind: Media,
        caption: Option<(&str, bool)>,
    ) -> SendResult {
        let (method, field) = kind.fields();
        let mut form = self.output.media_form(to, kind, None, None)?;
        let plain = caption.map(|(text, html)| {
            form.set("caption", text);
            form.set("parse_mode", if html { "HTML" } else { MARKDOWN });
            if html {
                text.to_owned()
            } else {
                markdown::plain(text)
            }
        });
        let bytes = fs::read(path)
            .await
            .map_err(|e| SendError::new(e.to_string()))?;
        form.files.push(upload(field, filename(path), bytes));
        super::metadata::attach(&mut form, kind, path, false).await;
        self.output
            .native(api, to, method, &mut form, plain.as_deref(), None)
            .await
            .and_then(|v| message_id(&v, method))
            .map(Sent::new)
            .map_err(|e| e.delivery(&to.chat_id))
    }

    pub async fn file(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        path: &str,
        kind: Media,
        name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        let mut filename = name
            .filter(|s| !s.is_empty())
            .map_or_else(|| filename(path), str::to_owned);
        let data = if kind == Media::Photo {
            super::raster::read(path).await
        } else {
            fs::read(path).await.map(|bytes| (bytes, false))
        };
        let (mut bytes, compressed) = match data {
            Ok(data) => data,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(missing(kind.label(), path));
            }
            Err(err) => {
                media_refused(kind.fields().0, path, &err.to_string());
                return self
                    .output
                    .fallback_media(api, to, kind, name, caption)
                    .await;
            }
        };
        if compressed {
            let stem = Path::new(&filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&filename);
            filename = format!("{stem}.jpg");
        }
        let (mut method_kind, encoded) = if matches!(kind, Media::Voice | Media::Audio) {
            audio_upload(path, kind, &mut bytes, &mut filename).await
        } else {
            (kind, None)
        };
        let upload_path = encoded.as_deref().and_then(Path::to_str).unwrap_or(path);
        loop {
            let (method, field) = method_kind.fields();
            let mut form = self.output.media_form(to, method_kind, caption, None)?;
            let uploaded = if compressed && method_kind == Media::Photo {
                format!("tg_compress_{:08x}.jpg", rand::random::<u32>())
            } else {
                filename.clone()
            };
            let contents = if method_kind == Media::Photo {
                bytes.clone()
            } else {
                std::mem::take(&mut bytes)
            };
            form.files.push(upload(field, uploaded, contents));
            super::metadata::attach(&mut form, method_kind, upload_path, true).await;
            let display = if kind == Media::Photo {
                Some(filename.as_str())
            } else {
                name
            };
            match self
                .output
                .transmit(api, to, method, form, caption, display)
                .await
            {
                Ok(sent) => return Ok(sent),
                Err(err) if err.retry_after.is_some() => return Err(err),
                Err(err) if err.is_final => {
                    return Ok(Sent {
                        raw_response: Some(Box::new(json!({"ambiguous":true,"error":err.text}))),
                        ..Sent::default()
                    });
                }
                Err(err) if method_kind == Media::Photo => {
                    media_refused(method, path, &err.text);
                    method_kind = Media::Document;
                }
                Err(err) => {
                    media_refused(method, path, &err.text);
                    return self
                        .output
                        .fallback_media(api, to, method_kind, display, caption)
                        .await;
                }
            }
        }
    }

    pub async fn image(
        self: &Arc<Self>,
        api: &Arc<Api>,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
        animated: bool,
    ) -> SendResult {
        let mut stage = Stage::Initial;
        let mut step = if animated {
            ImageStep::Animation
        } else {
            ImageStep::Url
        };
        loop {
            let result = self
                .image_attempt(api, to, url, caption, &mut step, stage)
                .await;
            let what = step.label();
            let Err(ref err) = result else { return result };
            let Some(wait) = err.retry_after else {
                return result;
            };
            if stage.retry_inline(wait, what, &err.text).await {
                continue;
            }
            let core = Arc::clone(self);
            let client = Arc::clone(api);
            let to = to.clone();
            let url = url.to_owned();
            let caption = caption.map(str::to_owned);
            let start = Instant::now();
            api.spawn(async move {
                if let Some(deadline) = start.checked_add(wait) {
                    sleep_until(deadline).await;
                }
                if core
                    .image_attempt(
                        &client,
                        &to,
                        &url,
                        caption.as_deref(),
                        &mut step,
                        Stage::Deferred,
                    )
                    .await
                    .is_ok()
                {
                    info!("[Telegram] Deferred upload of {what}: delivered");
                }
            });
            return Err(deferred_error(wait));
        }
    }

    pub(in crate::telegram) async fn image_request(
        &self,
        api: &Api,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
        step: ImageStep,
        stage: Stage,
    ) -> SendResult {
        let kind = if step == ImageStep::Animation {
            Media::Animation
        } else {
            Media::Photo
        };
        let mut form = self.output.media_form(
            to,
            kind,
            caption,
            (step != ImageStep::Upload).then_some(url),
        )?;
        if step == ImageStep::Upload {
            let bytes = self
                .cache
                .download_image(url, &self.gateway.settings())
                .await
                .map_err(SendError::new)?;
            form.files.push(Upload {
                disk: false,
                ..upload("photo", "application.octet-stream".to_owned(), bytes)
            });
        }
        let method = kind.fields().0;
        self.output
            .upload_once(api, to, (method, step.label()), &mut form, caption, stage)
            .await
            .and_then(|v| message_id(&v, method))
            .map(Sent::new)
            .map_err(|err| {
                if let Kind::Flood(wait) = err.kind
                    && stage != Stage::Deferred
                {
                    return SendError {
                        retry_after: Some(wait),
                        ..SendError::new(err.text)
                    };
                }
                let mut failure = err.delivery(&to.chat_id);
                if failure.is_final {
                    unconfirmed(step.label(), &failure.text);
                    failure.raw_response = Some(Box::new(
                        json!({"delivery_uncertain":true,"failure_notice_sent":true}),
                    ));
                }
                failure
            })
    }

    async fn image_attempt(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
        step: &mut ImageStep,
        stage: Stage,
    ) -> SendResult {
        for next in [ImageStep::Animation, ImageStep::Url, ImageStep::Upload] {
            if next == ImageStep::Animation && *step != next {
                continue;
            }
            *step = next;
            if next == ImageStep::Url
                && !self.cache.is_safe_url(url, &self.gateway.settings()).await
            {
                warn!("[Telegram] Blocked unsafe image URL (SSRF protection)");
                break;
            }
            let err = match self.image_request(api, to, url, caption, next, stage).await {
                Ok(sent) => return Ok(sent),
                Err(err) if err.is_final || err.retry_after.is_some() => return Err(err),
                Err(err) => err,
            };
            match next {
                ImageStep::Animation => error!(
                    "[Telegram] Failed to send Telegram animation, falling back to photo: {}",
                    err.text
                ),
                ImageStep::Url => warn!(
                    "[Telegram] URL-based send_photo failed, trying file upload: {}",
                    err.text
                ),
                ImageStep::Upload => error!(
                    "[Telegram] File upload send_photo also failed: {}",
                    err.text
                ),
            }
        }
        let body = caption
            .filter(|s| !s.is_empty())
            .map_or_else(|| url.to_owned(), |text| format!("{text}\n{url}"));
        crate::send::link(self.output.send(api, to, &body).await)
    }

    async fn one(
        self: &Arc<Self>,
        api: &Arc<Api>,
        to: &Recipient,
        image: &Image,
        animation: bool,
    ) -> SendResult {
        let caption = (!image.caption.is_empty()).then_some(image.caption.as_str());
        if let Some(path) = image.url.strip_prefix("file://") {
            let path = percent_decode_str(path).decode_utf8_lossy();
            self.file(api, to, &path, Media::Photo, None, caption).await
        } else {
            self.image(api, to, &image.url, caption, animation).await
        }
    }

    async fn album<'a>(
        &self,
        api: &Arc<Api>,
        to: &mut Recipient,
        images: &[&'a Image],
        (index, total): (usize, usize),
        batch: &mut Batch,
    ) -> Vec<&'a Image> {
        let mut prepared = Vec::new();
        let mut media = Vec::new();
        let mut form = Form::chat(&to.chat_id);
        for image in images {
            let mut item = json!({});
            if !image.caption.is_empty() {
                item["caption"] = json!(first_characters(&image.caption, 1024));
            }
            let Some(source) = batch.album_source(&mut form, &image.url).await else {
                continue;
            };
            item["media"] = json!(source);
            item["type"] = json!("photo");
            media.push(item);
            prepared.push(*image);
        }
        if media.is_empty() {
            return prepared;
        }
        form.set_json("media", &Value::Array(media));
        self.output.options.silence(&mut form, to);
        let Ok(route) = Route::media(to, &self.output.options) else {
            return prepared;
        };
        route.address(&mut form);
        route.reply(&mut form);
        info!(
            "[Telegram] Sending media group of {} photo(s) (chunk {index}/{total})",
            prepared.len()
        );
        let mut result = self
            .output
            .native(
                api,
                to,
                "sendMediaGroup",
                &mut form,
                None,
                Some("media group"),
            )
            .await;
        if let Err(err) = &result
            && err.kind == Kind::BadRequest
            && err.thread_not_found()
            && let Some(crate::telegram::route::Topic::Thread(thread)) = route.topic
            && !to
                .telegram
                .as_ref()
                .is_some_and(|v| v.dm_topic_reply_fallback || v.dm_topic_created_for_send)
        {
            warn!(
                "[Telegram] Thread {thread} not found for media group, retrying without message_thread_id"
            );
            self.output.prune(to, true);
            form.fields.retain(|(key, _)| key != "message_thread_id");
            result = self
                .output
                .native(
                    api,
                    to,
                    "sendMediaGroup",
                    &mut form,
                    None,
                    Some("media group"),
                )
                .await;
            if result.is_ok() {
                to.thread_id = None;
            }
        }
        let lost = result
            .as_ref()
            .is_err_and(|error| matches!(error.kind, Kind::Uncertain | Kind::Server));
        if let Err(error) = &result {
            if lost {
                warn!(
                    "[Telegram] send_media_group reply lost (chunk {index}/{total}); not resending, it may have been posted: {}",
                    error.text
                );
            } else {
                warn!(
                    "[Telegram] send_media_group refused (chunk {index}/{total}), falling back to per-image: {}",
                    error.text
                );
            }
        }
        if result.is_ok() || lost {
            batch.delivered = true;
            batch.ambiguous |= lost;
            prepared.clear();
        }
        prepared
    }

    pub async fn images(
        self: &Arc<Self>,
        api: &Arc<Api>,
        to: &mut Recipient,
        images: &[Image],
        pause: Duration,
        per_photo_fallback: bool,
    ) -> SendResult {
        if images.is_empty() {
            return Err(SendError::new("no images to send"));
        }
        let (gifs, photos): (Vec<_>, Vec<_>) = images.iter().partition(|img| {
            !img.url.starts_with("file://")
                && img
                    .url
                    .split('?')
                    .next()
                    .is_some_and(|path| path.to_ascii_lowercase().ends_with(".gif"))
        });
        let mut batch = Batch::default();
        for gif in gifs {
            if !pause.is_zero() {
                sleep(pause).await;
            }
            batch.track(gif, self.one(api, to, gif, true).await, true);
        }
        if photos.is_empty() {
            return if batch.delivered {
                Ok(Sent {
                    raw_response: batch
                        .ambiguous
                        .then(|| Box::new(json!({"ambiguous": true}))),
                    ..Sent::default()
                })
            } else {
                Err(SendError {
                    link_fallback: !batch.linked.is_empty(),
                    ..SendError::new("all images failed to send")
                })
            };
        }
        for (i, chunk) in photos.chunks(10).enumerate() {
            if i > 0 && !pause.is_zero() {
                sleep(pause).await;
            }
            let refused = self
                .album(
                    api,
                    to,
                    chunk,
                    (i + 1, photos.len().div_ceil(10)),
                    &mut batch,
                )
                .await;
            if !per_photo_fallback && !refused.is_empty() {
                batch.refused = refused
                    .into_iter()
                    .chain(photos.iter().skip((i + 1) * 10).copied())
                    .map(|image| (image.url.clone(), image.caption.clone()))
                    .collect();
                break;
            }
            for (j, image) in refused.into_iter().enumerate() {
                if j > 0 && !pause.is_zero() {
                    sleep(pause).await;
                }
                batch.track(image, self.one(api, to, image, false).await, false);
            }
        }
        batch.finish()
    }
}

pub(in crate::telegram) fn uncertain(result: &SendResult) -> bool {
    match result {
        Ok(sent) => sent.raw_response.as_deref(),
        Err(err) => err.raw_response.as_deref(),
    }
    .is_some_and(|raw| raw["delivery_uncertain"] == true || raw["ambiguous"] == true)
}

#[derive(Default)]
struct Batch {
    delivered: bool,
    ambiguous: bool,
    failed: Vec<(String, String)>,
    deferred: Vec<String>,
    linked: Vec<String>,
    refused: Vec<(String, String)>,
}
impl Batch {
    async fn album_source(&mut self, form: &mut Form, url: &str) -> Option<String> {
        let Some(path) = url.strip_prefix("file://") else {
            return Some(url.to_owned());
        };
        let path = percent_decode_str(path).decode_utf8_lossy();
        let (bytes, compressed) = match super::raster::read(&path).await {
            Ok(data) => data,
            Err(err) => {
                let reason = if err.kind() == std::io::ErrorKind::NotFound {
                    warn!("[Telegram] Skipping missing image in media group: {path}");
                    "file not found".into()
                } else {
                    err.to_string()
                };
                self.failed.push((path.into_owned(), reason));
                return None;
            }
        };
        let name = uuid::Uuid::new_v4().simple().to_string();
        form.files.push(upload(
            &name,
            if compressed {
                format!("tg_compress_{:08x}.jpg", rand::random::<u32>())
            } else {
                filename(&path)
            },
            bytes,
        ));
        Some(format!("attach://{name}"))
    }

    fn track(&mut self, image: &Image, result: SendResult, animation: bool) {
        let lost = uncertain(&result);
        self.ambiguous |= lost;
        self.delivered |= lost;
        match result {
            Ok(sent) if sent.link_fallback => self.linked.push(image.url.clone()),
            Ok(_) => self.delivered = true,
            Err(err) if !lost && !animation => {
                if err
                    .raw_response
                    .as_deref()
                    .is_some_and(|raw| raw["deferred_upload"] == true)
                {
                    self.deferred.push(image.url.clone());
                }
                let path = image.url.strip_prefix("file://").map_or_else(
                    || image.url.clone(),
                    |p| percent_decode_str(p).decode_utf8_lossy().into_owned(),
                );
                self.failed.push((
                    path,
                    if err.text.is_empty() {
                        "send failed".into()
                    } else {
                        err.text
                    },
                ));
            }
            Err(_) => (),
        }
    }
    fn finish(self) -> SendResult {
        let raw_response=(self.ambiguous||!self.failed.is_empty()||!self.linked.is_empty()||!self.refused.is_empty()).then(||Box::new(json!({"failed":self.failed,"linked":self.linked,"deferred":self.deferred,"refused":self.refused,"ambiguous":self.ambiguous})));
        if self.delivered {
            return Ok(Sent {
                raw_response,
                ..Sent::default()
            });
        }
        if !self.refused.is_empty() {
            return Err(SendError {
                raw_response,
                ..SendError::new("")
            });
        }
        let mut message = "all images failed to send".to_owned();
        if let Some((_, reason)) = self.failed.first() {
            message.push_str(": ");
            message.push_str(reason);
        }
        Err(SendError {
            raw_response,
            ..SendError::new(message)
        })
    }
}

#[cfg(test)]
#[test]
fn hermes_album_keeps_missing_and_uncertain_receipts() {
    let mut batch = Batch::default();
    let image = Image {
        url: "file:///absent.jpg".into(),
        caption: String::new(),
    };
    batch.track(&image, Err(SendError::new("file not found")), false);
    batch.track(
        &Image {
            url: "file:///sent.jpg".into(),
            caption: String::new(),
        },
        Err(SendError {
            raw_response: Some(Box::new(json!({"delivery_uncertain":true}))),
            ..SendError::new("timeout")
        }),
        false,
    );
    let raw = batch.finish().unwrap().raw_response.unwrap();
    assert_eq!(raw["failed"], json!([["/absent.jpg", "file not found"]]));
    assert_eq!(raw["ambiguous"], true);
}
