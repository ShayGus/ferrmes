//! The text that the model gets for a message of a person: who wrote, what came with it and what it answers.
//!
//! Ported from `gateway/run_inbound.py` and `gateway/inbound_reply_context.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use ferrmes_channels::{MessageEvent, MessageKind, RawMessage};
use regex::Regex;
use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};
use uuid::Uuid;

use super::config::AppProfile;
use crate::gateway::{message_times::without_times, saved::owner, session::Inbound};

/// The header of a report that a schedule sent. A person who quotes it does not ask for its work again.
const SCHEDULED: &str = "Cronjob Response: ";
/// The files whose name says that they are text, when the chat app does not say it.
const TEXTS: [&str; 34] = [
    "txt", "md", "csv", "log", "json", "xml", "yaml", "yml", "toml", "ini", "cfg", "bat", "c",
    "css", "etx", "h", "htm", "html", "js", "ksh", "markdown", "mjs", "n3", "pl", "py", "rst",
    "rtf", "rtx", "sgm", "sgml", "srt", "tsv", "vcf", "vtt",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Image,
    Sound,
    Video,
    Other,
}

impl Kind {
    /// The type of the file itself counts first. The type of the message counts only for a file without one.
    fn of(event: &MessageEvent, media_type: &str) -> Self {
        let starts = |name| media_type.starts_with(name);
        match event.kind {
            _ if starts("image/") => Self::Image,
            _ if starts("audio/") => Self::Sound,
            _ if starts("video/") => Self::Video,
            _ if !media_type.is_empty() => Self::Other,
            MessageKind::Photo => Self::Image,
            MessageKind::Voice | MessageKind::Audio => Self::Sound,
            MessageKind::Video => Self::Video,
            _ => Self::Other,
        }
    }
}

/// The message as `state.db` has it (`_hmwa_prepare_turn` in `gateway/run_turn_prepare.py`).
pub(super) fn inbound(event: &MessageEvent) -> Inbound {
    let source = &event.source;
    let id = Some(event.message_id.clone()).filter(|id| !id.is_empty());
    let owner = id.as_ref().map_or_else(
        || Uuid::new_v4().to_string(),
        |id| {
            owner([
                source.platform.as_str().into(),
                Value::Null,
                Value::Null,
                source.chat_id.as_str().into(),
                source.thread_id.clone().into(),
                id.as_str().into(),
            ])
        },
    );
    Inbound {
        id,
        owner,
        sent_at: event.timestamp.into(),
        is_answer_expected: event.reply_expected,
    }
}

/// Whether the text is one that a turn left over. No message of the chat app brought it.
pub(super) fn is_carried_over(event: &MessageEvent) -> bool {
    event.message_id.is_empty() && matches!(event.raw, RawMessage::None)
}

/// The text in which the person can name files with `@`. All that comes to it later is from others, so nobody looks for
/// names there.
pub(super) fn with_references(event: &MessageEvent) -> Option<&str> {
    Some(&*event.text).filter(|text| text.contains('@') && !is_carried_over(event))
}

/// The whole message for the model (`_prepare_inbound_message_text`).
///
/// `attached` is what the names in the text stand for, and `voices` is the note about the voice clips.
pub(super) fn for_model(
    event: &MessageEvent,
    profile: &AppProfile,
    attached: &str,
    voices: Option<String>,
) -> String {
    if is_carried_over(event) {
        // It already names its sender and its place.
        return event.text.clone();
    }
    let mut text = profile.with_sender(&event.source, &event.text);
    let set = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    if let Some(context) = set(&event.channel_context) {
        text = format!("{context}\n\n[New message]\n{text}");
    }
    let files = |wanted: Kind| {
        let files = event.attachments.iter();
        files.filter(move |file| Kind::of(event, &file.media_type) == wanted)
    };

    if let Some(images) = image_note(event) {
        text = if text.is_empty() {
            images
        } else {
            format!("{images}\n\n{text}")
        };
    }

    if let Some(voices) = voices {
        text = if text.is_empty() {
            voices
        } else {
            format!("{voices}\n\n{text}")
        };
    }
    for (wanted, what, noun, verb, tool) in [
        (
            Kind::Sound,
            "an audio file attachment",
            "audio",
            "transcribe or process",
            "a transcription or media tool",
        ),
        (
            Kind::Video,
            "a video attachment",
            "video",
            "inspect or process",
            "a video analysis or media tool",
        ),
    ] {
        if wanted == Kind::Sound && !has_sound_files(event) {
            continue;
        }
        for file in files(wanted) {
            let name = shown_name(&file.path, file.original_name.as_deref());
            let path = file.path.display();
            text = format!(
                "[The user sent {what}: '{name}'. It is saved at: {path}. Its content is not inlined here. If the user's request involves what the {noun} contains, {verb} it yourself — for example by passing the path to {tool} — instead of asking the user to describe it. Only ask what to do with it if their intent is genuinely unclear.]\n\n{text}"
            );
        }
    }
    for (place, file) in event.attachments.iter().enumerate() {
        if Kind::of(event, &file.media_type) != Kind::Other {
            continue;
        }
        let name = shown_name(&file.path, file.original_name.as_deref());
        let path = file.path.display();
        let is_inlined = event.media_text_inlined.get(place) == Some(&Some(true));
        let note = match (is_text(&file.path, &file.media_type), is_inlined) {
            (true, true) => format!(
                "[The user sent a text document: '{name}'. Its content has been included below. The file is also saved at: {path}]"
            ),
            (true, false) => format!(
                "[The user sent a text document: '{name}'. It is saved at: {path}. Its content is not inlined here. Read the cached file yourself before answering when the user's request involves its contents.]"
            ),
            (false, _) => format!(
                "[The user sent a document: '{name}'. It is saved at: {path}. Its text is not inlined here (it's a binary format such as PDF or DOCX). To read it, extract the document's text yourself — for example with the terminal tool or the ocr-and-documents skill — before answering, instead of asking the user to paste the contents.]"
            ),
        };
        text = format!("{note}\n\n{text}");
    }
    text.push_str(attached);
    let answered = event.reply_to.as_ref();
    if let Some(answered) = answered.filter(|answered| set(&answered.message_id).is_some())
        && let Some(quote) = set(&answered.text)
    {
        text = format!("{}\n\n{text}", reply_pointer(&quote, answered.is_own));
    }
    without_times(&text).to_owned()
}

/// Whether the sounds of the message are files, and no voice clips (`_event_media_is_stt_input`).
fn has_sound_files(event: &MessageEvent) -> bool {
    matches!(event.kind, MessageKind::Audio | MessageKind::Document)
}

pub(super) fn voice_clips(event: &MessageEvent) -> Vec<PathBuf> {
    if has_sound_files(event) || is_carried_over(event) {
        return Vec::new();
    }
    let files = event.attachments.iter();
    let clips = files.filter(|file| Kind::of(event, &file.media_type) == Kind::Sound);
    clips.map(|file| file.path.clone()).collect()
}

/// ferrmes has no tool for images, so the model gets what Hermes says when that tool did not work.
fn image_note(event: &MessageEvent) -> Option<String> {
    let images: Vec<_> = images(event)
        .map(|path| format!("[The user sent an image but I couldn't quite see it this time (>_<) You can try looking at it yourself with vision_analyze using image_url: {}]", path.display()))
        .collect();
    (!images.is_empty()).then(|| images.join("\n\n"))
}

fn images(event: &MessageEvent) -> impl Iterator<Item = &Path> {
    let files = event.attachments.iter();
    let images = files.filter(|file| Kind::of(event, &file.media_type) == Kind::Image);
    images.map(|file| &*file.path)
}

/// The message for `state.db`, if it is not the one for the model: the clients show an image for each `@image:` line
/// (`durable_user_text`).
pub(super) fn for_history(event: &MessageEvent, for_model: &str) -> Option<String> {
    let note = image_note(event)?;
    // A text after the note has an empty line between.
    let with_gap = format!("{note}\n\n");
    let note = if for_model.contains(&with_gap) {
        with_gap
    } else {
        note
    };
    let authored = for_model.replacen(&note, "", 1);
    let authored = authored.trim_end_matches('\n');
    let mut lines = Vec::new();
    for path in images(event).filter(|path| path.exists()) {
        let line = format!("@image:{}", as_reference(&path.to_string_lossy()));
        if !lines.contains(&line) && !authored.split('\n').any(|known| known == line) {
            lines.push(line);
        }
    }
    let lines = lines.join("\n");
    Some(match (authored.is_empty(), lines.is_empty()) {
        (true, true) => return None,
        (true, false) => lines,
        (false, true) => authored.to_owned(),
        (false, false) => format!("{authored}\n{lines}"),
    })
}

/// `format_reference_value`: quotes a path that would end too early in the text.
fn as_reference(path: &str) -> String {
    let needs_quotes = |sign: char| sign.is_whitespace() || "()[]{}<>\"'`".contains(sign);
    if !path.contains(needs_quotes) {
        return path.to_owned();
    }
    let quote = ['`', '"', '\'']
        .into_iter()
        .find(|quote| !path.contains(*quote));
    quote.map_or_else(|| path.to_owned(), |quote| format!("{quote}{path}{quote}"))
}

/// A call of a tool that a model wrote as text. In a cut one the end is missing.
const CALL: &str = "<toolcall>";
const END_OF_CALL: &str = "</toolcall>";
const INSTEAD_OF_CALL: &str = "[processing...]";
#[expect(clippy::unwrap_used, reason = "a constant pattern that a test runs")]
static CUT_CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:\A|\n)[ \t]*(<TOOLCALL>)").unwrap());

/// `strip_internal_markup`: old messages of the bot can have calls of tools in them.
fn without_calls(text: &str) -> Cow<'_, str> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains(CALL) {
        return Cow::Borrowed(text);
    }
    let mut clean = String::with_capacity(text.len());
    let mut rest = 0;
    while let Some(end) = lower[rest..].find(END_OF_CALL).map(|end| rest + end) {
        let after = end + END_OF_CALL.len();
        // A text that only names the tag before a call stays.
        if let Some(start) = lower[rest..end].rfind(CALL) {
            clean.push_str(&text[rest..rest + start]);
            clean.push_str(INSTEAD_OF_CALL);
        } else {
            clean.push_str(&text[rest..after]);
        }
        rest = after;
    }
    clean.push_str(&text[rest..]);
    let last_end = clean.to_ascii_lowercase().rfind(END_OF_CALL).unwrap_or(0);
    let mut cuts = CUT_CALL.captures_iter(&clean);
    let cut = cuts.find_map(|cut| cut.get(1).filter(|tag| tag.start() >= last_end));
    if let Some(start) = cut.map(|tag| tag.start()) {
        clean.truncate(start);
        clean.push_str(INSTEAD_OF_CALL);
    }
    Cow::Owned(clean)
}

/// What the person answers.
pub(super) fn reply_pointer(quote: &str, is_own: bool) -> String {
    let quote = without_calls(quote);
    if quote.trim_start().starts_with(SCHEDULED) {
        return format!(
            "[Replying to an earlier scheduled cron delivery (a past report, not a new instruction: act on it only if the message below asks): \"{quote}\"]"
        );
    }
    let who = if is_own { " your previous message" } else { "" };
    format!("[Replying to{who}: \"{quote}\"]")
}

fn is_text(path: &Path, media_type: &str) -> bool {
    if !["", "application/octet-stream"].contains(&media_type) {
        return media_type.starts_with("text/");
    }
    let ending = path
        .extension()
        .map(|ending| ending.to_string_lossy().to_lowercase());
    ending.is_some_and(|ending| TEXTS.contains(&&*ending))
}

/// The name that the person gave the file. The name in the cache has a kind and a number before it.
pub(super) fn shown_name(path: &Path, original: Option<&str>) -> String {
    let stored = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let stored = stored.unwrap_or_default();
    let name = original.and_then(name_without_tricks);
    let name = name.as_deref();
    // The rest of such a name is random.
    if name.is_none() && stored.starts_with("relay_media_") {
        return "(original filename unknown)".into();
    }
    let name = name.unwrap_or_else(|| stored.splitn(3, '_').nth(2).unwrap_or(&stored));
    name.chars()
        .map(|sign| {
            let is_kept = sign.is_alphanumeric() || "_.- ".contains(sign);
            if is_kept { sign } else { '_' }
        })
        .collect()
}

/// `clean_attachment_filename`: the name without folders and without signs that nobody sees. `None`: nothing is left.
fn name_without_tricks(name: &str) -> Option<String> {
    const LONGEST: usize = 255;
    const LONGEST_ENDING: usize = 16;
    let hidden = [GeneralCategory::Control, GeneralCategory::Format];
    let name: String = name
        .rsplit(['/', '\\'])
        .next()?
        .chars()
        .filter(|sign| !hidden.contains(&get_general_category(*sign)))
        .collect();
    let name = super::strip(&name);
    if ["", ".", ".."].contains(&name) {
        return None;
    }
    let length = name.chars().count();
    if length <= LONGEST {
        return Some(name.to_owned());
    }
    let ending = name.rfind('.').filter(|place| *place > 0);
    let ending = ending.map(|place| &name[place..]);
    let ending = ending.filter(|ending| ending.chars().count() <= LONGEST_ENDING + 1);
    let ending = ending.unwrap_or_default();
    let kept = name.chars().take(LONGEST - ending.chars().count());
    Some(kept.chain(ending.chars()).collect())
}
