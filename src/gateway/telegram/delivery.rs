//! Sends the answer of a turn: its text first, then its images and files.
//!
//! The rules, the texts and the log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::HashSet,
    mem,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_channels::{
    Channel as _, ChatKind, Image, MessageEvent, Recipient, SendError, SendResult, SessionSource,
    TelegramChannel, TelegramRoute, send_with_retry,
};
use ferrmes_yaml::Yaml;
use percent_encoding::percent_decode_str;
use serde_json::Value;
use tokio::time::sleep;
use tracing::{debug, error, info, warn};

use super::{ledger, runner::Bot};
use crate::gateway::{
    Gateway,
    media_extract::{
        ExtractedImage, MediaItem, MediaPolicy, extract_images, extract_local_files, extract_media,
        filter_local_delivery_paths, filter_media_delivery_paths,
        strip_media_directives_for_display,
    },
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

/// Optional delivery-ledger context for a turn's final response.
pub(super) struct LedgerBracket<'d> {
    pub(super) gateway: &'d Arc<Gateway>,
    pub(super) bot: &'d Arc<Bot>,
    pub(super) yaml: &'d Yaml,
    pub(super) route: &'d str,
    pub(super) scope: &'d str,
    pub(super) event: &'d MessageEvent,
    pub(super) is_ephemeral: bool,
    pub(super) turn_token: Option<String>,
}

/// How the answers of one turn go out.
pub(super) struct Delivery<'d> {
    pub(super) channel: &'d Arc<TelegramChannel>,
    pub(super) to: Recipient,
    pub(super) policy: &'d MediaPolicy,
    /// The files that this conversation already got. An answer that names one again does not send it again.
    pub(super) known_files: &'d Mutex<HashSet<String>>,
    pub(super) shows_warnings: bool,
    pub(super) pause: Duration,
    pub(super) ledger: Option<LedgerBracket<'d>>,
}

/// The text of an answer and what goes with it.
struct Parts {
    text: String,
    images: Vec<Image>,
    files: Vec<File>,
    as_document: bool,
}

/// A file of this computer that goes with an answer.
#[derive(Clone)]
struct File {
    path: String,
    is_voice: bool,
    /// The model wrote `MEDIA:` before it. A bare path in the text is never a sound to play.
    is_tagged: bool,
}

/// A photo with the footer below it.
struct Captioned {
    address: String,
    footer: String,
}

impl Delivery<'_> {
    /// `is_shown` says that the chat has the text already, because it grew there.
    pub(super) async fn send(
        &mut self,
        answer: &str,
        footer: &str,
        is_shown: bool,
        is_notice: bool,
        delivery_uncertain: bool,
    ) -> Delivered {
        if is_shown {
            return self
                .send_after_the_stream(answer, footer, delivery_uncertain)
                .await;
        }
        let mut delivered = Delivered::default();
        let mut parts = self.take_apart(answer, is_notice);
        let captioned = (parts.text.is_empty() && !footer.is_empty())
            .then(|| Self::put_below_photo(&mut parts, footer))
            .flatten();
        let text = match (
            parts.text.is_empty(),
            footer.is_empty() || captioned.is_some(),
        ) {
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
            let obligation_id = if let Some(ctx) = &mut self.ledger {
                let id = ledger::record_final(
                    ctx.gateway,
                    ctx.yaml,
                    ctx.route,
                    ctx.event,
                    &text,
                    ctx.is_ephemeral,
                )
                .await;
                if id.is_some()
                    && let Some(token) = ctx.turn_token.take()
                {
                    release_turn_marker(ctx.gateway, ctx.route, ctx.scope, token).await;
                }
                id
            } else {
                None
            };
            info!(target: BASE, "[Telegram] Sending response ({} chars) to {}", text.chars().count(), to.chat_id);
            let sent = send_with_retry(self.channel.as_ref(), &to, &text).await;
            if let (Some(ctx), Some(id)) = (&self.ledger, obligation_id) {
                ledger::finalize_final(ctx.gateway, ctx.bot, &id, &sent, self.channel).await;
            }
            delivered.note(&sent);
        }
        self.send_files(parts, captioned, &mut delivered).await;
        if !delivered.was_tried && !answer.trim().is_empty() {
            error!(
                target: BASE,
                "[Telegram] response_delivery_dropped: non-empty response ({} chars) produced no delivered message or attachment for {} (empty after extract, recovery yielded nothing).",
                answer.chars().count(),
                self.to.chat_id,
            );
        }
        delivered
    }

    /// The files that the model names on purpose, and the footer (`_deliver_media_from_response`). A bare path in a text
    /// that grew is only text, and a file that fails is only in the log.
    async fn send_after_the_stream(
        &mut self,
        answer: &str,
        footer: &str,
        delivery_uncertain: bool,
    ) -> Delivered {
        let media = extract_media(answer, self.policy);
        let (files, _) = filter_media_delivery_paths(&media.items, self.policy);
        let (images, _) = extract_images(&media.cleaned);
        let mut parts = Parts {
            text: String::new(),
            images: Vec::new(),
            files: files.into_iter().map(tagged).collect(),
            as_document: media.as_document || answer.contains("[[as_document]]"),
        };
        parts.images = take_photos(&mut parts, |_| true);
        parts.images.extend(images.into_iter().map(image));
        let captioned = put_caption(&mut parts.images, footer);
        let to = self.beside();
        let mut has_caption = false;
        if !parts.images.is_empty() {
            let sent = self
                .channel
                .send_images(&to, &parts.images, Duration::ZERO)
                .await;
            has_caption = captioned.is_some_and(|captioned| captioned.has_landed(&sent));
            self.remember_photos(&parts.images, &sent);
            if let Err(problem) = sent {
                warn!(target: "gateway.run", "[Telegram] Post-stream image batch delivery failed: {}", problem.text);
            }
        }
        for file in &parts.files {
            match self.send_file(&to, file).await {
                Ok(_) => self.remember(&file.path),
                Err(problem) => {
                    warn!(target: "gateway.run", "[Telegram] Post-stream media delivery failed: {}", problem.text);
                }
            }
        }
        if delivery_uncertain && !answer.is_empty() && self.ledger.is_some() {
            let extracted = self.take_apart(answer, false).text;
            if !extracted.is_empty()
                && let Some(ctx) = &mut self.ledger
            {
                let saved = ledger::ledger_attempted_final(
                    ctx.gateway,
                    ctx.bot,
                    ctx.yaml,
                    ctx.route,
                    ctx.event,
                    &extracted,
                    "Timed out: the streamed send may not have landed",
                )
                .await;
                if saved && let Some(token) = ctx.turn_token.take() {
                    release_turn_marker(ctx.gateway, ctx.route, ctx.scope, token).await;
                }
            }
        }
        if !footer.is_empty() && !has_caption {
            let to = Recipient {
                notify: self.to.notify,
                ..to
            };
            if let Err(problem) = self.channel.send(&to, footer).await {
                debug!(target: "gateway.run", "trailing footer send failed: {}", problem.text);
            }
        }
        Delivered {
            was_tried: true,
            has_arrived: true,
        }
    }

    /// The place of a file or a footer. It is no reply to the message, as in Hermes.
    fn beside(&self) -> Recipient {
        Recipient {
            notify: Some(true),
            reply_to: None,
            ..self.to.clone()
        }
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
        let local = local.into_iter().map(|path| File {
            path,
            is_voice: false,
            is_tagged: false,
        });
        Parts {
            text,
            images: images.into_iter().map(image).collect(),
            files: files.into_iter().map(tagged).chain(local).collect(),
            as_document: media.as_document || answer.contains("[[as_document]]"),
        }
    }

    /// Puts the line below the last photo, if it would be a message of its own (`footer_onto_photo_caption`).
    fn put_below_photo(parts: &mut Parts, footer: &str) -> Option<Captioned> {
        if parts.as_document {
            return None;
        }
        let mut with_photos = Parts {
            text: String::new(),
            images: parts.images.clone(),
            files: parts.files.clone(),
            as_document: false,
        };
        let mut photos = take_photos(&mut with_photos, |file| file.is_tagged);
        with_photos.images.append(&mut photos);
        let captioned = put_caption(&mut with_photos.images, footer)?;
        *parts = with_photos;
        Some(captioned)
    }

    fn remember(&self, path: &str) {
        let mut known = self
            .known_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        known.insert(path.to_owned());
    }

    /// Only a photo that the chat has is a known one.
    fn remember_photos(&self, photos: &[Image], sent: &SendResult) {
        let has_landed = |photo: &&Image| has_landed(&photo.url, sent);
        for photo in photos.iter().filter(has_landed) {
            if let Some(path) = photo.url.strip_prefix("file://") {
                self.remember(&percent_decode_str(path).decode_utf8_lossy());
            }
        }
    }

    /// `_deliver_attachments`.
    async fn send_files(
        &self,
        mut parts: Parts,
        captioned: Option<Captioned>,
        delivered: &mut Delivered,
    ) {
        let images = mem::take(&mut parts.images);
        if !images.is_empty() {
            info!(target: BASE, "[Telegram] Extracted {} image(s) to send as attachments", images.len());
            self.send_photos(&images, captioned, delivered).await;
        }
        let photos = take_photos(&mut parts, |_| true);
        if !photos.is_empty() {
            self.send_photos(&photos, None, delivered).await;
        }
        let to = self.beside();
        for file in &parts.files {
            if !self.pause.is_zero() {
                sleep(self.pause).await;
            }
            let sent = self.send_file(&to, file).await;
            delivered.note(&sent);
            match sent {
                Ok(_) => self.remember(&file.path),
                Err(problem) => {
                    let is_told = raw(problem.raw_response.as_deref(), "failure_notice_sent");
                    let ending = ending(&file.path);
                    let kind = match () {
                        () if file.is_voice || is_sound(&ending) => "audio",
                        () if VIDEOS.contains(&&*ending) => "video",
                        () => "file",
                    };
                    self.tell_of_loss(&file.path, kind, &problem, is_told).await;
                }
            }
        }
    }

    /// `_send_image_batch`. A footer whose photo did not come is a message of its own.
    async fn send_photos(
        &self,
        photos: &[Image],
        captioned: Option<Captioned>,
        delivered: &mut Delivered,
    ) {
        let to = self.beside();
        let sent = self.channel.send_images(&to, photos, self.pause).await;
        delivered.note(&sent);
        self.remember_photos(photos, &sent);
        if let Err(problem) = &sent {
            let is_told = problem.link_fallback
                || ["failure_notice_sent", "linked", "deferred"]
                    .iter()
                    .any(|name| raw(problem.raw_response.as_deref(), name));
            self.tell_of_loss("", "image", problem, is_told).await;
        }
        if let Some(captioned) = captioned.filter(|captioned| !captioned.has_landed(&sent)) {
            delivered.note(&send_with_retry(self.channel.as_ref(), &to, &captioned.footer).await);
        }
    }

    async fn send_file(&self, to: &Recipient, file: &File) -> SendResult {
        let (path, ending) = (&*file.path, ending(&file.path));
        let is_audio =
            file.is_tagged && SOUNDS.contains(&&*ending) && (file.is_voice || is_sound(&ending));
        if is_audio {
            self.channel.send_audio(to, path, None, file.is_voice).await
        } else if VIDEOS.contains(&&*ending) {
            self.channel.send_video(to, path, None).await
        } else {
            self.channel.send_document(to, path, None, None).await
        }
    }

    /// `_notify_media_delivery_failure`. `is_told`: the chat already knows it, or gets the file later.
    async fn tell_of_loss(&self, path: &str, kind: &str, problem: &SendError, is_told: bool) {
        warn!(target: BASE, "[Telegram] Failed to send media ({kind}): {}", problem.text);
        if !self.shows_warnings || is_told {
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
        let to = Recipient {
            notify: self.to.notify,
            ..self.beside()
        };
        if let Err(problem) = self.channel.send(&to, &text).await {
            debug!(target: BASE, "[Telegram] Could not send media-delivery-failure notice: {}", problem.text);
        }
    }
}

impl Captioned {
    /// `caption_landed`. A photo that comes later or as a link has the footer too.
    fn has_landed(&self, sent: &SendResult) -> bool {
        has_landed(&self.address, sent)
    }
}

async fn release_turn_marker(gateway: &Gateway, route: &str, scope: &str, token: String) {
    let route = route.to_owned();
    let scope = scope.to_owned();
    let now = ledger::now_epoch();
    if let Err(problem) = gateway
        .storage
        .write(move |store| store.clear_turn_active(&route, &scope, &token, now))
        .await
    {
        debug!(target: BASE, "clear_turn_active failed: {problem}");
    }
}

/// Whether the chat has this photo, gets it later or has its link.
fn has_landed(address: &str, sent: &SendResult) -> bool {
    let raw = match sent {
        Ok(sent) => &sent.raw_response,
        Err(problem) => &problem.raw_response,
    };
    let names = |list: &str| {
        let list = raw.as_deref().and_then(|raw| raw[list].as_array());
        list.is_some_and(|list| list.iter().any(|item| *item == *address))
    };
    if names("deferred") || names("linked") {
        return true;
    }
    let path = address.strip_prefix("file://").unwrap_or(address);
    let path = percent_decode_str(path).decode_utf8_lossy();
    let lost = raw.as_deref().and_then(|raw| raw["failed"].as_array());
    let is_lost = lost.is_some_and(|lost| {
        lost.iter()
            .any(|item| item[0] == *address || item[0] == *path)
    });
    sent.is_ok() && !is_lost
}

/// Whether the answer of the channel says this.
fn raw(raw: Option<&Value>, name: &str) -> bool {
    raw.is_some_and(|raw| match &raw[name] {
        Value::Bool(is_so) => *is_so,
        Value::Array(list) => !list.is_empty(),
        _ => false,
    })
}

/// Only these endings are a sound in Telegram without `[[audio_as_voice]]`.
fn is_sound(ending: &str) -> bool {
    ["mp3", "m4a"].contains(&ending)
}

fn tagged(file: MediaItem) -> File {
    File {
        path: file.path,
        is_voice: file.is_voice,
        is_tagged: true,
    }
}

fn image(image: ExtractedImage) -> Image {
    Image {
        url: image.url,
        caption: image.alt,
    }
}

/// Takes the photos out of the files. All of them go out in one album.
fn take_photos(parts: &mut Parts, is_wanted: impl Fn(&File) -> bool) -> Vec<Image> {
    if parts.as_document {
        return Vec::new();
    }
    let is_photo =
        |file: &File| !file.is_voice && is_wanted(file) && IMAGES.contains(&&*ending(&file.path));
    let (photos, files): (Vec<_>, _) = parts.files.drain(..).partition(is_photo);
    parts.files = files;
    let photos = photos.iter().map(|file| Image {
        url: file_address(&file.path),
        caption: String::new(),
    });
    photos.collect()
}

/// Puts the footer below the last photo that does not move, if it fits (`caption_with_footer`). The result of an album
/// does not name a moving one that failed.
fn put_caption(photos: &mut [Image], footer: &str) -> Option<Captioned> {
    let moves = |address: &str| {
        let address = address.to_lowercase();
        address
            .split('?')
            .next()
            .is_some_and(|path| Path::new(path).extension().is_some_and(|end| end == "gif"))
    };
    let photo = photos
        .iter_mut()
        .rfind(|photo| !footer.is_empty() && !moves(&photo.url))?;
    let caption = if photo.caption.is_empty() {
        footer.to_owned()
    } else {
        format!("{}\n\n{footer}", photo.caption)
    };
    if caption.encode_utf16().count() > CAPTION {
        return None;
    }
    photo.caption = caption;
    Some(Captioned {
        address: photo.url.clone(),
        footer: footer.to_owned(),
    })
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
