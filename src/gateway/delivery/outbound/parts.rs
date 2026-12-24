//! Small decisions about a message with files: which function of the adapter takes a file, and where the text goes.

use serde_json::{Map, Value, json};

use super::clean;
use crate::gateway::{
    delivery::{
        media::{AUDIO, PICTURES, VIDEOS, ending},
        objects::shown,
        python_text::{len, strip},
        values::is_true,
    },
    pattern::{Pattern, group},
    python::first_letters,
    rules::{
        Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const VOICES: [&str; 2] = [".ogg", ".opus"];
const PAPERS: [&str; 8] = [
    ".pdf", ".doc", ".docx", ".txt", ".md", ".csv", ".xlsx", ".zip",
];

/// A password in a link.
static IN_LINK: Pattern = Pattern::new(
    r"([?&](?:access_token|api[_-]?key|auth[_-]?token|token|signature|sig)=)([^&#\s]+)",
    "i",
);
/// A password after its name.
static NAMED: Pattern = Pattern::new(
    r"\b(access_token|api[_-]?key|auth[_-]?token|signature|sig)\s*=\s*([^\s,;]+)",
    "i",
);

/// A file and whether it is a voice message.
pub(super) type File = Tuple<(String, Value)>;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.outbound.senders:_media_caption_split",
        &[],
        |call, text: Option<String>, media_files: Option<Vec<Value>>, max_caption_len: usize| {
            let files = media_files.unwrap_or_default();
            let caption = caption(text.as_deref(), &files, max_caption_len);
            let rest = if caption.is_some() {
                Some(String::new())
            } else {
                text
            };
            Tuple {
                items: (caption, rest),
            }
        }
    ),
    flow!(
        "gateway.outbound.senders:_sanitize_error_text",
        &[],
        |call, text: Value| async {
            let clean = "gateway.outbound.senders:redact_sensitive_text";
            let any = Live::argument(call, "text");
            let text: String = any.function(clean, [text]).await?;
            Ok(without_passwords(&text))
        }
    ),
    flow!(
        "gateway.outbound.senders:_error",
        &[],
        |call, message: String| async {
            let text = clean(&Live::argument(call, "message"), &message).await?;
            Ok(json!({ "error": text }))
        }
    ),
    plain!(
        "gateway.outbound.senders:_success",
        &[],
        |call, platform: Value, chat_id: Value, warnings: Value, fields: Dict| {
            let mut answer = Map::new();
            answer.insert("success".to_owned(), true.into());
            answer.insert("platform".to_owned(), platform);
            answer.insert("chat_id".to_owned(), chat_id);
            answer.extend(fields.0);
            if is_true(&warnings) {
                answer.insert("warnings".to_owned(), warnings);
            }
            answer
        }
    ),
    plain!(
        "gateway.outbound.senders:_adapter_media_method",
        &[],
        |call, ext: String, voice: Value, force_document: Value| Tuple {
            items: way(&ext, is_true(&voice), is_true(&force_document)),
        }
    ),
    plain!(
        "gateway.outbound.send:_describe_media_for_mirror",
        &[],
        |call, media_files: Vec<File>| describe(&media_files)
    ),
    plain!(
        "gateway.outbound.send:_bounded_send_error",
        &[],
        |call, detail: Value, max_chars: usize| bounded(&detail, max_chars)
    ),
];

/// The text of an error without the passwords in links and after names such as `api_key`.
pub(in crate::gateway) fn without_passwords(text: &str) -> String {
    let start = |found: &_| group(found, 1).unwrap_or_default().to_owned();
    let text = IN_LINK.replace(text, |found| start(found) + "***");
    NAMED.replace(&text, |found| start(found) + "=***")
}

/// The text that goes with the file as its caption. Else the text goes as a message of its own.
pub(in crate::gateway) fn caption(
    text: Option<&str>,
    files: &[Value],
    most: usize,
) -> Option<String> {
    let text = strip(text.unwrap_or_default());
    let [file] = files else {
        return None;
    };
    let file = file.get("$tuple").unwrap_or(file);
    let ending = ending(file.get(0)?.as_str()?);
    let ending = ending.as_str();
    let is_fine =
        PICTURES.contains(&ending) || VIDEOS.contains(&ending) || PAPERS.contains(&ending);
    let is_voice = file.get(1).is_some_and(is_true);
    let does_fit = !text.is_empty() && len(text) <= most;
    (does_fit && is_fine && !is_voice).then(|| text.to_owned())
}

/// The function of the adapter for a file, and the word for the file in an error.
pub(super) fn way(ending: &str, is_voice: bool, is_document: bool) -> (&'static str, &'static str) {
    if is_document {
        ("send_document", "document")
    } else if PICTURES.contains(&ending) {
        ("send_image_file", "image")
    } else if VIDEOS.contains(&ending) {
        ("send_video", "video")
    } else if is_voice {
        ("send_voice", "audio")
    } else {
        ("send_document", "document")
    }
}

/// Whether the file goes as sound. `is_voice` is the word of the model about it.
pub(super) fn is_sound(ending: &str, is_voice: bool) -> bool {
    AUDIO.contains(&ending) || (VOICES.contains(&ending) && is_voice)
}

/// The line for the saved chat, when a message has only files.
pub(super) fn describe(files: &[File]) -> String {
    let [
        Tuple {
            items: (path, is_voice),
        },
    ] = files
    else {
        return match files.len() {
            0 => String::new(),
            count => format!("[Sent {count} media attachments]"),
        };
    };
    let ending = ending(path);
    let ending = ending.as_str();
    if is_true(is_voice) && VOICES.contains(&ending) {
        return "[Sent voice message]".to_owned();
    }
    let kind = if PICTURES.contains(&ending) {
        "image"
    } else if VIDEOS.contains(&ending) {
        "video"
    } else if AUDIO.contains(&ending) {
        "audio"
    } else {
        "document"
    };
    format!("[Sent {kind} attachment]")
}

/// The text of an error of a plugin. It can be very long.
pub(super) fn bounded(detail: &Value, most: usize) -> String {
    let text = if is_true(detail) {
        shown(detail)
    } else {
        "send failed".to_owned()
    };
    if len(&text) <= most {
        text
    } else {
        format!("{}...", first_letters(&text, most.saturating_sub(3)))
    }
}
