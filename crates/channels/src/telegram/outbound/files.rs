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
use tracing::{info, warn};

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
        name: name.to_owned(),
        filename,
        bytes,
    }
}

async fn voice(path: &str) -> Option<Vec<u8>> {
    let output = Command::new("ffmpeg")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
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
            "pipe:1",
        ])
        .output();
    let result = timeout(Duration::from_secs(60), output).await.ok()?.ok()?;
    (result.status.success() && !result.stdout.is_empty()).then_some(result.stdout)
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
        standalone: bool,
    ) -> Result<Value, Error> {
        let chat = to.chat_id.as_str();
        let mut attempts = 0;
        let mut retried = false;
        loop {
            let err = match api.call(method, form).await {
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
            let Some(wait) = super::send_delay(attempts).filter(|_| {
                err.kind == Kind::Server || method != "sendMediaGroup" && err.kind == Kind::Unsent
            }) else {
                return Err(err);
            };
            if method == "sendMediaGroup" {
                warn!(
                    "[Telegram] Telegram 5xx on media group (attempt {}/3), resending it in {:.1}s: {}",
                    attempts + 1,
                    wait.as_secs_f64(),
                    err.text
                );
            } else {
                let what = match method {
                    _ if standalone => "media upload",
                    "sendPhoto" if form.files.is_empty() => "URL photo",
                    "sendPhoto" => "photo",
                    "sendVideo" => "video",
                    "sendVoice" => "voice",
                    "sendAudio" => "audio",
                    "sendAnimation" => "animation",
                    _ => "document",
                };
                warn!(
                    "[Telegram] {what} not sent (attempt {}/3), retrying in {}s: {}",
                    attempts + 1,
                    wait.as_secs(),
                    err.text
                );
            }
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
            form.files
                .push(upload("document", filename, part.as_bytes().to_vec()));
            let mut answer = self
                .native(api, &target, "sendDocument", &mut form, caption, false)
                .await;
            if let Err(Error {
                kind: Kind::Flood(wait),
                ..
            }) = &answer
                && *wait <= flood::INLINE
            {
                sleep(*wait).await;
                answer = self
                    .native(api, &target, "sendDocument", &mut form, caption, false)
                    .await;
            }
            let message = answer.ok()?;
            landed.ids.push(message_id(&message, "sendDocument").ok()?);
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
        let peer = self.traffic.chat(chat);
        let mut retried = false;
        let mut waits = 0;
        loop {
            let guard = peer.lock().await;
            let pending = self.traffic.remaining(chat).await;
            let wait = if let Some(wait) = pending {
                wait
            } else {
                match self
                    .native(api, to, method, &mut form, caption, false)
                    .await
                {
                    Ok(value) => {
                        return message_id(&value, method)
                            .map(Sent::new)
                            .map_err(|e| e.delivery(chat));
                    }
                    Err(Error {
                        kind: Kind::Flood(wait),
                        ..
                    }) => {
                        self.traffic.flood(chat, wait).await;
                        wait
                    }
                    Err(error) => {
                        let mut failure = error.delivery(chat);
                        if failure.is_final && form.files.is_empty() {
                            failure.raw_response = Some(Box::new(
                                json!({"delivery_uncertain":true,"failure_notice_sent":true}),
                            ));
                        }
                        return Err(failure);
                    }
                }
            };
            drop(guard);
            if !retried && pending.is_none() && wait <= flood::INLINE {
                retried = true;
                sleep(wait).await;
                continue;
            }
            if retried && pending.is_some() && wait <= flood::INLINE && waits < 3 {
                waits += 1;
                sleep(wait).await;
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
            return Err(SendError {
                raw_response: Some(Box::new(
                    json!({"failure_notice_sent":true,"deferred_upload":true}),
                )),
                ..flood::refused(wait, false)
            });
        }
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
    async fn retry_upload(&self, api: &Api, upload: &mut Deferred) -> Result<(), Error> {
        let to = &upload.to;
        let peer = self.traffic.chat(&to.chat_id);
        let mut waits = 0;
        loop {
            let guard = peer.lock().await;
            if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
                drop(guard);
                sleep(wait).await;
                if waits == 3 {
                    return Err(Error::new(Kind::Flood(wait), "Telegram flood window open"));
                }
                waits += 1;
                continue;
            }
            let result = self
                .native(
                    api,
                    to,
                    upload.method,
                    &mut upload.form,
                    upload.caption.as_deref(),
                    false,
                )
                .await;
            if let Err(Error {
                kind: Kind::Flood(wait),
                ..
            }) = &result
            {
                self.traffic.flood(&to.chat_id, *wait).await;
                drop(guard);
                sleep(*wait).await;
            }
            return result.map(|_| ());
        }
    }

    async fn deferred(&self, api: &Arc<Api>, mut upload: Deferred) {
        let kind = loop {
            match self.retry_upload(api, &mut upload).await {
                Ok(()) => return,
                // Telegram may have delivered it. Never echo or duplicate
                // an upload after an ambiguous response.
                Err(error) if error.kind == Kind::Uncertain => return,
                Err(_) => (),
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
        super::metadata::attach(&mut form, kind, path).await;
        self.output
            .native(api, to, method, &mut form, plain.as_deref(), true)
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
            Err(_) => {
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
        let mut method_kind = kind;
        if matches!(kind, Media::Voice | Media::Audio) {
            let ext = path
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase());
            method_kind = match ext.as_deref() {
                Some("ogg" | "opus") => Media::Voice,
                _ if kind == Media::Voice
                    && let Some(data) = voice(path).await =>
                {
                    bytes = data;
                    filename = format!("voice_transcode_{:08x}.ogg", rand::random::<u32>());
                    Media::Voice
                }
                Some("mp3" | "m4a") => Media::Audio,
                _ => Media::Document,
            };
        }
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
            super::metadata::attach(&mut form, method_kind, path).await;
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
                Err(_) if method_kind == Media::Photo => method_kind = Media::Document,
                Err(_) => {
                    return self
                        .output
                        .fallback_media(api, to, method_kind, display, caption)
                        .await;
                }
            }
        }
    }

    pub async fn image(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
        animated: bool,
    ) -> SendResult {
        if animated {
            let form = self
                .output
                .media_form(to, Media::Animation, caption, Some(url))?;
            match self
                .output
                .transmit(api, to, "sendAnimation", form, caption, None)
                .await
            {
                Ok(sent) => return Ok(sent),
                Err(err) if err.retry_after.is_some() || err.is_final => return Err(err),
                Err(_) => (),
            }
        }
        let profile = self.gateway.settings();
        if self.cache.is_safe_url(url, &profile).await {
            match self.direct_photo(api, to, url, caption).await {
                Ok(sent) => return Ok(sent),
                Err(err) if err.retry_after.is_some() || err.is_final => return Err(err),
                Err(_) => (),
            }
            if let Ok(bytes) = self.cache.download_image(url, &profile).await {
                let mut form = self.output.media_form(to, Media::Photo, caption, None)?;
                form.files.push(upload(
                    "photo",
                    "application.octet-stream".to_owned(),
                    bytes,
                ));
                match self
                    .output
                    .transmit(api, to, "sendPhoto", form, caption, None)
                    .await
                {
                    Ok(sent) => return Ok(sent),
                    Err(err) if err.retry_after.is_some() || err.is_final => return Err(err),
                    Err(_) => (),
                }
            }
        }
        let body = caption
            .filter(|s| !s.is_empty())
            .map_or_else(|| url.to_owned(), |text| format!("{text}\n{url}"));
        self.output.send(api, to, &body).await.map(|sent| Sent {
            link_fallback: true,
            ..sent
        })
    }

    pub async fn direct_photo(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
    ) -> SendResult {
        let form = self
            .output
            .media_form(to, Media::Photo, caption, Some(url))?;
        self.output
            .transmit(api, to, "sendPhoto", form, caption, None)
            .await
    }

    async fn one(
        &self,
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
            let source = if let Some(path) = image.url.strip_prefix("file://") {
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
                        batch.failed.push((path.into_owned(), reason));
                        continue;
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
                format!("attach://{name}")
            } else {
                image.url.clone()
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
            .native(api, to, "sendMediaGroup", &mut form, None, false)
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
                .native(api, to, "sendMediaGroup", &mut form, None, false)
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
        &self,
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
