//! Files in both directions.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

use serde_json::{Value, json};
use tokio::fs;
use tracing::{error, info, warn};

use super::{
    Account, LOG,
    graph::Kind,
    message,
    value::{WrongForm, get, word},
};
use crate::{
    Attachment, Recipient, SendError, SendResult,
    ffmpeg::to_opus_with,
    python::{
        mime::{self, BINARY, Scope},
        os_error_text, str_repr, strip,
    },
    text::first_characters,
    whatsapp::{is_text_document, text_of_document},
};

const MEGABYTE: u64 = 1024 * 1024;
/// A longer text is not a part of the message, and the agent reads the file.
const LONGEST_TEXT: u64 = 100 * 1024;
const OPUS: &str = "audio/ogg; codecs=opus";

/// A file on its way to a person.
pub(super) struct File<'f> {
    kind: &'static str,
    /// The longest file of this kind that Meta takes.
    most_bytes: u64,
    usual_type: &'static str,
    media_type: Option<&'static str>,
    caption: Option<&'f str>,
    /// The name that the person sees.
    name: Option<&'f str>,
}

impl<'f> File<'f> {
    fn new(kind: &'static str, most_bytes: u64, usual_type: &'static str) -> Self {
        Self {
            kind,
            most_bytes,
            usual_type,
            media_type: None,
            caption: None,
            name: None,
        }
    }

    pub(super) fn image(caption: Option<&'f str>) -> Self {
        Self {
            caption,
            ..Self::new("image", 5 * MEGABYTE, "image/jpeg")
        }
    }

    pub(super) fn video(caption: Option<&'f str>) -> Self {
        Self {
            caption,
            ..Self::new("video", 16 * MEGABYTE, "video/mp4")
        }
    }

    pub(super) fn document(name: &'f str, caption: Option<&'f str>) -> Self {
        Self {
            caption,
            name: Some(name),
            ..Self::new("document", 100 * MEGABYTE, BINARY)
        }
    }

    /// Meta shows no caption with a sound, though a caption is still saved in `SentIndex`.
    fn audio(media_type: Option<&'static str>, caption: Option<&'f str>) -> Self {
        Self {
            media_type,
            caption,
            ..Self::new("audio", 16 * MEGABYTE, "audio/mpeg")
        }
    }

    async fn type_of(&self, path: &str) -> String {
        if let Some(media_type) = self.media_type {
            return media_type.to_owned();
        }
        let types = mime::types().await.ok();
        types
            .and_then(|types| types.guess(path, Scope::Strict))
            .unwrap_or_else(|| self.usual_type.to_owned())
    }
}

/// `os.path.basename(path)`.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn is_web_address(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

fn is_mp3(path: &str) -> bool {
    path.to_lowercase().ends_with(".mp3")
}

/// `str(error)` for an error of a file.
fn file_error(error: &io::Error, path: &Path) -> String {
    let path = str_repr(&path.to_string_lossy());
    error.raw_os_error().map_or_else(
        || error.to_string(),
        |number| format!("[Errno {number}] {}: {path}", os_error_text(number)),
    )
}

impl Account {
    /// Sends a file of this computer, or the address of one. Meta gets a file from its address by itself.
    pub(super) async fn send_file(
        &self,
        to: &Recipient,
        source: &str,
        file: File<'_>,
    ) -> SendResult {
        let mut block = if is_web_address(source) {
            json!({"link": source})
        } else {
            json!({"id": self.upload(source, &file).await.map_err(SendError::new)?})
        };
        let caption = file.caption.filter(|caption| !caption.is_empty());
        if let Some(caption) = caption
            && file.kind != "audio"
        {
            block["caption"] = caption.into();
        }
        if let Some(name) = file.name.filter(|name| !name.is_empty()) {
            block["filename"] = name.into();
        }
        let chat = &to.chat_id;
        let payload = message(chat, file.kind, &block, to.reply_to.as_deref());
        let sent = self.post(&payload, Kind::Media(file.kind)).await?;
        let id = sent.message_id.as_deref().filter(|id| !id.is_empty());
        if let Some(id) = id.filter(|_| !is_web_address(source)) {
            // Somebody can answer this file later, and then the agent sees it again.
            let attachment = Attachment::new(source, file.type_of(source).await);
            self.sent.record_media(chat, id, &[attachment]).await;
            if let Some(caption) = caption {
                self.sent.record(chat, id, caption).await;
            }
        }
        Ok(sent)
    }

    async fn upload(&self, path: &str, file: &File<'_>) -> Result<String, String> {
        let Some(client) = self.graph.client().await else {
            return Err("Not connected".to_owned());
        };
        let Ok(found) = fs::metadata(path).await else {
            return Err(format!("File not found: {path}"));
        };
        let (name, size, most, kind) = (file_name(path), found.len(), file.most_bytes, file.kind);
        if size > most {
            return Err(format!(
                "File {name} is {size} bytes; Cloud API {kind} cap is {most} bytes"
            ));
        }
        let bytes = fs::read(path).await.map_err(|error| {
            let reason = file_error(&error, Path::new(path));
            error!(target: LOG, "[whatsapp_cloud] media upload failed\nOSError: {reason}");
            reason
        })?;
        let media_type = file.type_of(path).await;
        let sent = self
            .graph
            .upload(&client, name.to_owned(), &media_type, bytes);
        sent.await.map_err(|reason| {
            if reason.is_empty() {
                // Hermes goes on after an error without a text, and then it has no id.
                "Exactly one of media_id or media_link must be set".to_owned()
            } else {
                reason
            }
        })
    }

    /// Sends a sound as a voice message. Meta shows only Opus that way, so an MP3 file gets a new form first.
    pub(super) async fn send_voice(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        if is_web_address(path) || !is_mp3(path) || fs::metadata(path).await.is_err() {
            return self.send_file(to, path, File::audio(None, caption)).await;
        }
        let Some(ffmpeg) = self.settings.ffmpeg.as_deref() else {
            if !self.told_of_no_ffmpeg.swap(true, Ordering::Relaxed) {
                warn!(
                    target: LOG,
                    "[whatsapp_cloud] ffmpeg not found on PATH — voice messages will be delivered as MP3 audio \
                     attachments instead of native voice notes (green waveform bubble). Install ffmpeg to enable: \
                     Windows `winget install Gyan.FFmpeg`, macOS `brew install ffmpeg`, Linux package manager.",
                );
            }
            return self.send_audio(to, path, caption).await;
        };
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        let opus = format!("{stem}.ogg");
        if !to_opus_with(ffmpeg, path, &opus).await {
            return self.send_audio(to, path, caption).await;
        }
        let sent = self
            .send_file(to, &opus, File::audio(Some(OPUS), caption))
            .await;
        // The new form was for this message only.
        drop(fs::remove_file(&opus).await);
        sent
    }

    /// Sends a sound as a file.
    pub(super) async fn send_audio(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        let media_type = is_mp3(path).then_some("audio/mpeg");
        self.send_file(to, path, File::audio(media_type, caption))
            .await
    }

    /// Gets the file of a message (`_collect_inbound_media`). A document without words gets its name as the text.
    pub(super) async fn take_file(
        &self,
        kind: &str,
        content: &Value,
        body: &mut String,
    ) -> Result<Option<Attachment>, WrongForm> {
        let id = word(get(content, "id")?);
        if id.is_empty() {
            return Ok(None);
        }
        let named_type = word(get(content, "mime_type")?);
        let file = self.download(&id, &named_type).await;
        if let Some((path, _)) = &file {
            info!(
                target: LOG,
                "[whatsapp_cloud] cached inbound {kind} media: {}",
                path.display(),
            );
        } else {
            warn!(
                target: LOG,
                "[whatsapp_cloud] failed to download inbound {kind} (id={id}) — agent will see message metadata but not \
                 the binary",
            );
        }
        let name = word(get(content, "filename")?);
        if kind == "document" && body.is_empty() && !name.is_empty() {
            *body = format!("[Document: {name}]");
        }
        Ok(file.map(|(path, media_type)| {
            let mut types = [media_type, named_type].into_iter();
            let media_type = types.find(|media_type| !media_type.is_empty());
            Attachment::new(path, media_type.unwrap_or_else(|| BINARY.to_owned()))
        }))
    }

    /// `_download_media_to_cache`. The second value is the type that Meta says.
    async fn download(&self, id: &str, named_type: &str) -> Option<(PathBuf, String)> {
        let client = self.graph.client().await?;
        // The id is a part of an address and of the name of a file.
        let is_plain = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        if !is_plain {
            warn!(
                target: LOG,
                "[whatsapp_cloud] refusing malformed media id {}",
                str_repr(first_characters(id, 64)),
            );
            return None;
        }
        let (bytes, media_type) = self.graph.download(&client, id).await?;
        let ending = match ending_for(named_type).await {
            Some(ending) => ending,
            None => ending_for(&media_type)
                .await
                .unwrap_or_else(|| ".bin".to_owned()),
        };
        let folder = self.settings.media.clone();
        let home = self.settings.home.clone();
        let path = folder.join(format!("{id}{ending}"));
        let written = tokio::task::spawn_blocking(move || {
            match ferrmes_storage::make_profile_dir(&folder, Some(&home)) {
                Ok(()) => {}
                Err(ferrmes_storage::StoreError::NoProfileHome(home)) => {
                    return Err(format!(
                        "FileNotFoundError: Named profile home does not exist: {}. \
                         Create the profile explicitly before using it.",
                        home.display()
                    ));
                }
                Err(ferrmes_storage::StoreError::File { path, source }) => {
                    return Err(format!("OSError: {}", file_error(&source, &path)));
                }
                Err(error) => return Err(format!("OSError: {error}")),
            }
            std::fs::write(&path, bytes)
                .map_err(|error| format!("OSError: {}", file_error(&error, &path)))?;
            Ok(path)
        })
        .await;
        let path = match written {
            Ok(Ok(path)) => path,
            Ok(Err(reason)) => {
                error!(
                    target: LOG,
                    "[whatsapp_cloud] failed to write cached media (id={id})\n{reason}",
                );
                return None;
            }
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        };
        Some((path, media_type))
    }

    /// Puts the text of a document before the words of the person. `false`: the file has no such text.
    pub(super) async fn put_text_into(&self, path: &Path, body: &mut String) -> bool {
        if !is_text_document(path) {
            return false;
        }
        let read = async {
            let size = fs::metadata(path).await?.len();
            if size > LONGEST_TEXT {
                info!(
                    target: LOG,
                    "[whatsapp_cloud] skipping text injection for {} ({size} bytes > {LONGEST_TEXT})",
                    path.display(),
                );
                return Ok(None);
            }
            fs::read(path).await.map(Some)
        };
        let bytes = match read.await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return false,
            Err(error) => {
                error!(
                    target: LOG,
                    "[whatsapp_cloud] failed to read document text: {}\nOSError: {}",
                    path.display(),
                    file_error(&error, path),
                );
                return false;
            }
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let text = format!("[Content of {name}]:\n{}", text_of_document(&bytes));
        *body = if body.is_empty() {
            text
        } else {
            format!("{text}\n\n{body}")
        };
        true
    }
}

/// The ending of a file with this type. Some endings that Python knows are not usual, and other programs refuse them
/// (`_ext_for_mime`).
async fn ending_for(media_type: &str) -> Option<String> {
    let media_type = media_type.split(';').next().unwrap_or_default();
    let media_type = strip(media_type).to_lowercase();
    let usual = match media_type.as_str() {
        "" => return None,
        "audio/ogg" | "audio/x-opus+ogg" | "audio/opus" => ".ogg",
        "audio/mp4" | "audio/x-m4a" => ".m4a",
        "image/jpeg" => ".jpg",
        other => {
            let types = mime::types().await.ok()?;
            return types.known_extension(other).map(str::to_owned);
        }
    };
    Some(usual.to_owned())
}
