//! Sends the answer of a turn: its text first, then its images and files.
//!
//! The rules, the texts and the log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::HashSet,
    path::Path,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use ferrmes_channels::{
    Channel as _, ChatKind, Image, MessageEvent, Recipient, SendError, SendResult, SessionSource,
    TelegramChannel, TelegramRoute, send_with_retry,
};
use tokio::time::sleep;
use tracing::{debug, error, info, warn};

use crate::gateway::media_extract::{
    MediaPolicy, extract_images, extract_local_files, extract_media, filter_local_delivery_paths,
    filter_media_delivery_paths, strip_media_directives_for_display,
};

const BASE: &str = "gateway.platforms.base";
const IMAGES: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];
const VIDEOS: [&str; 6] = ["mp4", "mov", "avi", "mkv", "webm", "3gp"];
const SOUNDS: [&str; 7] = ["ogg", "opus", "mp3", "m2a", "wav", "m4a", "flac"];
/// The longest text below a photo, in units of UTF-16.
const CAPTION: usize = 1024;

/// The place of an answer (`_reply_anchor_for_event` and `_thread_metadata_for_source`).
pub(super) fn recipient(event: &MessageEvent) -> Recipient {
    let source = &event.source;
    let set = |id: &Option<String>| id.clone().filter(|id| !id.is_empty());
    let is_direct = source.chat_kind == ChatKind::Direct;
    let answered = event.reply_to.as_ref();
    let own = Some(event.message_id.clone()).filter(|id| !id.is_empty());
    let anchor = match (&event.reply_anchor_override, set(&source.thread_id)) {
        (Some(anchor), _) => Some(anchor.clone()),
        (None, None) => own,
        (None, Some(_)) if !is_direct => None,
        (None, Some(_)) => own
            .or_else(|| answered.and_then(|reply| reply.message_id.clone()))
            .filter(|id| !id.is_empty()),
    };
    to(source, anchor)
}

/// The place of a message that answers no other one.
pub(super) fn to(source: &SessionSource, anchor: Option<String>) -> Recipient {
    let set = |id: &Option<String>| id.clone().filter(|id| !id.is_empty());
    let thread_id = set(&source.thread_id);
    let is_topic = source.chat_kind == ChatKind::Direct && thread_id.is_some();
    let telegram = is_topic.then(|| TelegramRoute {
        dm_topic_reply_fallback: true,
        direct_messages_topic_id: thread_id.clone().filter(|id| id != "1"),
        reply_to_message_id: anchor.clone().or_else(|| set(&source.message_id)),
        ..TelegramRoute::default()
    });
    Recipient {
        chat_id: source.chat_id.clone(),
        thread_id,
        reply_to: anchor,
        notify: None,
        telegram,
    }
}

/// What came out of all sends for one answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Delivered {
    pub(super) was_tried: bool,
    pub(super) has_arrived: bool,
}

impl Delivered {
    fn note(&mut self, sent: &SendResult) {
        self.was_tried = true;
        self.has_arrived |= sent.is_ok();
    }
}

/// How the answers of one turn go out.
pub(super) struct Delivery<'d> {
    pub(super) channel: &'d TelegramChannel,
    pub(super) to: Recipient,
    pub(super) policy: &'d MediaPolicy,
    /// The files that this conversation already got. An answer that names one again does not send it again.
    pub(super) known_files: &'d Mutex<HashSet<String>>,
    pub(super) shows_warnings: bool,
    pub(super) pause: Duration,
}

/// The text of an answer and what goes with it.
struct Parts {
    text: String,
    images: Vec<Image>,
    files: Vec<(String, bool)>,
    as_document: bool,
}

impl Delivery<'_> {
    /// `is_shown` says that the chat has the text already, because it grew there.
    pub(super) async fn send(
        &self,
        answer: &str,
        footer: &str,
        is_shown: bool,
        is_notice: bool,
    ) -> Delivered {
        let mut delivered = Delivered::default();
        let mut parts = self.take_apart(answer, is_notice);
        let is_own_message = is_shown || parts.text.is_empty();
        let mut footer = footer;
        if !footer.is_empty() && is_own_message && self.put_below_photo(&mut parts, footer) {
            footer = "";
        }
        if is_shown {
            delivered = Delivered {
                was_tried: true,
                has_arrived: true,
            };
        } else {
            let text = match (parts.text.is_empty(), footer.is_empty()) {
                (_, true) => parts.text.clone(),
                (true, false) => footer.to_owned(),
                (false, false) => format!("{}\n\n{footer}", parts.text),
            };
            if !text.is_empty() {
                let to = Recipient {
                    notify: Some(true),
                    ..self.to.clone()
                };
                self.channel.stop_typing(&to).await;
                info!(target: BASE, "[Telegram] Sending response ({} chars) to {}", text.chars().count(), to.chat_id);
                delivered.note(&send_with_retry(self.channel, &to, &text).await);
            }
        }
        self.send_files(&parts, &mut delivered).await;
        if is_shown && !footer.is_empty() {
            if let Err(problem) = self.channel.send(&self.to, footer).await {
                debug!(target: "gateway.run", "trailing footer send failed: {}", problem.text);
            }
        } else if !delivered.was_tried && !answer.trim().is_empty() {
            error!(
                target: BASE,
                "[Telegram] response_delivery_dropped: non-empty response ({} chars) produced no delivered message or attachment for {} (empty after extract, recovery yielded nothing).",
                answer.chars().count(),
                self.to.chat_id,
            );
        }
        delivered
    }

    /// `_extract_response_content`.
    fn take_apart(&self, answer: &str, is_notice: bool) -> Parts {
        let media = extract_media(answer, self.policy);
        let (files, _) = filter_media_delivery_paths(&media.items, self.policy);
        let (images, text) = extract_images(&media.cleaned);
        let mut text = strip_media_directives_for_display(&text, self.policy)
            .trim()
            .to_owned();
        if !images.is_empty() {
            info!(target: BASE, "[Telegram] extract_images found {} image(s) in response ({} chars)", images.len(), media.cleaned.chars().count());
        }
        let mut local = Vec::new();
        if !is_notice {
            let (found, rest) = extract_local_files(&text, self.policy);
            text = rest;
            local = filter_local_delivery_paths(&found, self.policy);
            let known = self
                .known_files
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let (old, new): (Vec<_>, Vec<_>) =
                local.into_iter().partition(|path| known.contains(path));
            if !old.is_empty() {
                info!(target: BASE, "[Telegram] Suppressing {} bare local file path(s) already delivered in this session", old.len());
            }
            local = new;
        }
        if !local.is_empty() {
            info!(target: BASE, "[Telegram] extract_local_files found {} file(s) in response", local.len());
        }
        if text.is_empty() && images.is_empty() && local.is_empty() && files.is_empty() {
            let rest = strip_media_directives_for_display(&media.cleaned, self.policy);
            if !rest.trim().is_empty() {
                warn!(
                    target: BASE,
                    "[Telegram] response_delivery_recovered: extract pipeline reduced a non-empty response ({} chars) to empty with no attachment; delivering recovered original to {}",
                    answer.chars().count(),
                    self.to.chat_id,
                );
                rest.trim().clone_into(&mut text);
            }
        }
        let files = files.into_iter().map(|file| (file.path, file.is_voice));
        let images = images.into_iter().map(|image| Image {
            url: image.url,
            caption: image.alt,
        });
        Parts {
            text,
            images: images.collect(),
            files: files
                .chain(local.into_iter().map(|path| (path, false)))
                .collect(),
            as_document: media.as_document || answer.contains("[[as_document]]"),
        }
    }

    /// Puts the line below the last photo, if it would be a message of its own (`footer_onto_photo_caption`).
    fn put_below_photo(&self, parts: &mut Parts, footer: &str) -> bool {
        if parts.as_document || footer.encode_utf16().count() > CAPTION {
            return false;
        }
        let photo = parts
            .files
            .iter()
            .rposition(|(path, _)| IMAGES.contains(&&*ending(path)));
        if let Some(place) = photo {
            let (path, _) = parts.files.remove(place);
            // The photos of files go out after those of addresses, so this one is the last of all.
            let mut own = self.photos(parts);
            own.push(Image {
                url: file_address(&path),
                caption: footer.to_owned(),
            });
            parts.images.append(&mut own);
            self.remember(&path);
            return true;
        }
        let Some(image) = parts.images.last_mut() else {
            return false;
        };
        let caption = if image.caption.is_empty() {
            footer.to_owned()
        } else {
            format!("{}\n\n{footer}", image.caption)
        };
        let fits = caption.encode_utf16().count() <= CAPTION;
        if fits {
            image.caption = caption;
        }
        fits
    }

    /// Takes the photos out of the files. All of them go out in one album.
    fn photos(&self, parts: &mut Parts) -> Vec<Image> {
        if parts.as_document {
            return Vec::new();
        }
        let is_photo =
            |(path, is_voice): &(String, bool)| !is_voice && IMAGES.contains(&&*ending(path));
        let (photos, files) = parts.files.drain(..).partition(is_photo);
        parts.files = files;
        let photos: Vec<(String, bool)> = photos;
        photos
            .into_iter()
            .map(|(path, _)| {
                self.remember(&path);
                Image {
                    url: file_address(&path),
                    caption: String::new(),
                }
            })
            .collect()
    }

    fn remember(&self, path: &str) {
        let mut known = self
            .known_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        known.insert(path.to_owned());
    }

    /// `_deliver_attachments`.
    async fn send_files(&self, parts: &Parts, delivered: &mut Delivered) {
        let to = Recipient {
            notify: Some(true),
            ..self.to.clone()
        };
        if !parts.images.is_empty() {
            info!(target: BASE, "[Telegram] Extracted {} image(s) to send as attachments", parts.images.len());
            let sent = self
                .channel
                .send_images(&to, &parts.images, self.pause)
                .await;
            delivered.note(&sent);
            if let Err(problem) = sent {
                self.tell_of_loss("", "image", &problem).await;
            }
        }
        let mut rest = Parts {
            text: String::new(),
            images: Vec::new(),
            files: parts.files.clone(),
            as_document: parts.as_document,
        };
        let photos = self.photos(&mut rest);
        if !photos.is_empty() {
            let sent = self.channel.send_images(&to, &photos, self.pause).await;
            delivered.note(&sent);
            if let Err(problem) = sent {
                self.tell_of_loss("", "image", &problem).await;
            }
        }
        for (path, is_voice) in &rest.files {
            if !self.pause.is_zero() {
                sleep(self.pause).await;
            }
            let ending = ending(path);
            let is_sound =
                SOUNDS.contains(&&*ending) && (*is_voice || ["mp3", "m4a"].contains(&&*ending));
            let sent = if is_sound {
                self.channel.send_audio(&to, path, None, *is_voice).await
            } else if VIDEOS.contains(&&*ending) {
                self.channel.send_video(&to, path, None).await
            } else {
                self.channel.send_document(&to, path, None, None).await
            };
            delivered.note(&sent);
            match sent {
                Ok(_) => self.remember(path),
                Err(problem) => {
                    let kind = match () {
                        () if is_sound => "audio",
                        () if VIDEOS.contains(&&*ending) => "video",
                        () => "file",
                    };
                    self.tell_of_loss(path, kind, &problem).await;
                }
            }
        }
    }

    /// `_notify_media_delivery_failure`.
    async fn tell_of_loss(&self, path: &str, kind: &str, problem: &SendError) {
        warn!(target: BASE, "[Telegram] Failed to send media ({kind}): {}", problem.text);
        if !self.shows_warnings || problem.link_fallback || problem.is_final {
            return;
        }
        let name = Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy())
            .filter(|_| kind == "file");
        let text = match name {
            Some(name) => format!("⚠️ Couldn't deliver the {kind} attachment ({name})."),
            None => format!("⚠️ Couldn't deliver the {kind} attachment."),
        };
        if let Err(problem) = self.channel.send(&self.to, &text).await {
            debug!(target: BASE, "[Telegram] Could not send media-delivery-failure notice: {}", problem.text);
        }
    }
}

fn ending(path: &str) -> String {
    Path::new(path)
        .extension()
        .map_or_default(|ending| ending.to_string_lossy().to_lowercase())
}

fn digit(number: u8) -> char {
    char::from_digit(number.into(), 16).map_or('0', |digit| digit.to_ascii_uppercase())
}

/// `file://` and the path, with the signs that an address cannot have as `%XX`.
fn file_address(path: &str) -> String {
    let mut address = "file://".to_owned();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/_.-~".contains(&byte) {
            address.push(char::from(byte));
        } else {
            address.extend(['%', digit(byte >> 4), digit(byte & 15)]);
        }
    }
    address
}
