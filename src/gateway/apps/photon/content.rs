//! The content of a message in iMessage: a text, a link with its picture, a file, or a group of these.

use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    access::app_text::plain_text,
    commands::{
        function,
        step::{Step, new},
    },
    pattern::Pattern,
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::Object},
};

macro_rules! rule {
    ($name:literal, |$call:ident| $work:expr) => {
        Rule::plain(
            concat!("plugins.platforms.photon.adapter:", $name),
            &[],
            |$call| $work,
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    rule!("_sidecar_payload_text", |call| {
        let (text, marks): (String, Value) = (call.get("text")?, call.get("send_markdown")?);
        Some(for_the_app(&text, is_true(&marks)).into())
    }),
    rule!("_url_only_candidate", |call| {
        let text: Option<String> = call.get("text")?;
        Some(
            link(&text.unwrap_or_default())
                .ok()?
                .map(str::to_owned)
                .into(),
        )
    }),
    rule!("_format_richlink_content", |call| {
        Some(shown_link(&call.get("content")?).into())
    }),
    rule!("_group_item_contents", |call| {
        let content: Value = call.get("content")?;
        Some(parts(&content).cloned().collect::<Vec<_>>().into())
    }),
    rule!("_richlink_url_from_content", |call| {
        let content: Value = call.get("content")?;
        Some(link_in(&content).ok()?.into())
    }),
    rule!("_is_richlink_preview_attachment", |call| {
        Some(is_picture_of_link(&call.get("payload")?).into())
    }),
    rule!("_richlink_preview_label", |call| {
        Some(label(&call.get("content")?).into())
    }),
    rule!("_is_richlink_preview_content", |call| {
        Some(is_only_pictures_of_link(&call.get("content")?).into())
    }),
    rule!("_is_voice_payload", |call| {
        Some(is_voice(&call.get("payload")?).into())
    }),
    rule!("_cached_media_type", |call| {
        let file: Value = call.get("payload")?;
        let (mime, voice): (String, bool) = (call.get("mime")?, call.get("is_voice")?);
        Some(kept_kind(&file, &mime, voice).into())
    }),
    rule!("_reply_inner", |call| {
        let content: Value = call.get("content")?;
        Some(own_part(&content).clone().into())
    }),
    rule!("_carries_voice", |call| {
        Some(has_voice(&call.get("content")?).into())
    }),
    rule!("_mention_gate_text", |call| {
        Some(typed(&call.get("content")?).into())
    }),
    rule!("_attachment_message_type", |call| {
        let mime: Option<String> = call.get("mime")?;
        let kind = kind_of(&mime.unwrap_or_default());
        Some(json!(Object::name(&format!("{HERE}MessageType.{kind}"))).into())
    }),
    rule!("_attachment_label", |call| {
        let (kind, name): (String, String) = (call.get("kind")?, call.get("name")?);
        Some(format!("[{kind}: {name}]").into())
    }),
    rule!("PhotonAdapter._normalize_chat_key", |call| {
        Some(key_of(&call.get::<String>("chat_id")?).into())
    }),
    rule!("_sent_text_key", |call| {
        let chat: Option<String> = call.get("chat_id")?;
        let chat = chat.filter(|chat| !chat.is_empty());
        Some(chat.map(|chat| key_of(&chat).to_owned()).into())
    }),
    function!(
        "plugins.platforms.photon.adapter:_richlink_candidate",
        |call| {
            let text: String = call.get("text")?;
            only_a_link(&Live::argument(&call, "text"), &text).await
        }
    ),
    function!(
        "plugins.platforms.photon.adapter:_markdown_enabled",
        |call| { has_marks(&Live::name(&call, HERE)).await }
    ),
];

/// Only Python can say what this address is.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ForPython;

/// The text of a field. One that is missing is empty.
pub(super) fn text<'v>(content: &'v Value, name: &str) -> &'v str {
    content
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

pub(super) fn kind(content: &Value) -> &str {
    text(content, "type")
}

/// A field as a text. Python counts a zero and the like as nothing.
fn words(content: &Value, name: &str) -> String {
    let value = content.get(name).filter(|value| is_true(value));
    value.map_or_else(String::new, str_of)
}

/// The text for the program of Photon. It shows the marks of Markdown only in a text without an address, so they stay
/// out of all other texts.
pub(super) fn for_the_app(text: &str, has_marks: bool) -> String {
    static ADDRESS: Pattern = Pattern::new(r#"https?://[^\s)'"<>]+"#, "i");
    if has_marks && ADDRESS.find(text).is_none() {
        text.to_owned()
    } else {
        plain_text(text, true)
    }
}

/// The address, when a text is only one address.
pub(super) fn link(text: &str) -> Result<Option<&str>, ForPython> {
    static ADDRESS: Pattern = Pattern::new(r"https?://\S+", "i");
    let text = strip(text);
    if ADDRESS.fits(text).is_none() {
        return Ok(None);
    }
    let Some((_, rest)) = text.split_once("://") else {
        return Ok(None);
    };
    let place = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // Python refuses some of these.
    if text.contains(['[', ']']) || !text.is_ascii() {
        return Err(ForPython);
    }
    Ok((!place.is_empty()).then_some(text))
}

fn shown_link(content: &Value) -> String {
    let [address, title, about] = ["url", "title", "summary"].map(|name| {
        let text = words(content, name);
        strip(&text).to_owned()
    });
    let about = if about == title { String::new() } else { about };
    let mut parts = vec![title, about, address];
    parts.retain(|part| !part.is_empty());
    if parts.is_empty() {
        "[Photon rich link received with no URL]".to_owned()
    } else {
        parts.join("\n")
    }
}

/// The parts of a group.
pub(super) fn parts(content: &Value) -> impl Iterator<Item = &Value> {
    let items = content.get("items").and_then(Value::as_array);
    let parts = items.into_iter().flatten();
    parts.filter_map(|item| item.get("content").filter(|part| part.is_object()))
}

/// The address of a link in a message.
pub(super) fn link_in(content: &Value) -> Result<Option<String>, ForPython> {
    match kind(content) {
        "text" => Ok(link(text(content, "text"))?.map(str::to_owned)),
        "richlink" => Ok(link(text(content, "url"))?.map(str::to_owned)),
        "group" => {
            for part in parts(content) {
                if let Some(address) = link_in(part)? {
                    return Ok(Some(address));
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// iMessage sends the picture of a link as a file after it.
fn is_picture_of_link(file: &Value) -> bool {
    kind(file) == "attachment"
        && ["name", "id"].iter().any(|name| {
            let name = words(file, name).to_lowercase();
            name.contains(".pluginpayloadattachment")
        })
}

pub(super) fn label(content: &Value) -> String {
    let label = |file: &Value| {
        let names = ["name", "id"].iter().map(|name| words(file, name));
        let name = names.into_iter().find(|name| !name.is_empty());
        name.unwrap_or_else(|| "(unnamed)".to_owned())
    };
    match kind(content) {
        "attachment" => label(content),
        "group" => {
            let labels: Vec<_> = parts(content).map(label).collect();
            if labels.is_empty() {
                "(group)".to_owned()
            } else {
                labels.join(", ")
            }
        }
        _ => "(unknown)".to_owned(),
    }
}

/// Whether the message has only pictures of a link.
pub(super) fn is_only_pictures_of_link(content: &Value) -> bool {
    if is_picture_of_link(content) {
        return true;
    }
    let count = content
        .get("items")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    kind(content) == "group"
        && count > 0
        && parts(content).count() == count
        && parts(content).all(is_picture_of_link)
}

/// Whether it is a voice message. iMessage can send one as a file without a name.
pub(super) fn is_voice(file: &Value) -> bool {
    kind(file) == "voice"
        || kind(file) == "attachment"
            && (ends_in_caf(file) || text(file, "mimeType") == "audio/x-caf")
}

fn ends_in_caf(file: &Value) -> bool {
    words(file, "name").to_lowercase().ends_with(".caf")
}

/// The kind of a file in the store. A voice message is always a sound, else nobody would listen to it.
pub(super) fn kept_kind(file: &Value, mime: &str, is_voice: bool) -> String {
    let mime = if is_voice && !mime.to_lowercase().starts_with("audio/") {
        if ends_in_caf(file) {
            "audio/x-caf"
        } else {
            "audio/mp4"
        }
    } else if mime.is_empty() {
        "application/octet-stream"
    } else {
        mime
    };
    mime.to_owned()
}

/// What the person sent, without the message that it answers.
pub(super) fn own_part(content: &Value) -> &Value {
    let part = content.get("content").filter(|part| part.is_object());
    part.filter(|_| kind(content) == "reply").unwrap_or(content)
}

pub(super) fn has_voice(content: &Value) -> bool {
    if kind(content) == "group" {
        parts(content).any(is_voice)
    } else {
        is_voice(content)
    }
}

/// What the person typed. It does not touch the files.
pub(super) fn typed(content: &Value) -> String {
    match kind(content) {
        "text" => text(content, "text").to_owned(),
        "richlink" => shown_link(content),
        "group" => {
            let mut texts: Vec<_> = parts(content).map(typed).collect();
            texts.retain(|text| !text.is_empty());
            texts.join("\n")
        }
        _ => String::new(),
    }
}

/// The name in `MessageType` of Hermes for a file.
pub(super) fn kind_of(mime: &str) -> &'static str {
    match mime.to_lowercase().split_once('/') {
        Some(("image", _)) => "PHOTO",
        Some(("video", _)) => "VIDEO",
        Some(("audio", _)) => "AUDIO",
        _ => "DOCUMENT",
    }
}

/// The text for a part that is no file, or `None` for a file and for a group.
pub(super) fn shown(content: &Value) -> Option<String> {
    match kind(content) {
        "text" => Some(text(content, "text").to_owned()),
        "richlink" => Some(shown_link(content)),
        "attachment" | "voice" | "group" => None,
        _ => {
            let kind = content
                .get("type")
                .map_or_else(|| "None".to_owned(), str_of);
            Some(format!("[Photon content type not handled: {kind}]"))
        }
    }
}

/// The key of a chat. A chat with one person has two names, a long one and the phone number.
pub(super) fn key_of(chat: &str) -> &str {
    static PERSON: Pattern = Pattern::new(r"^any;-;(\+\d{6,})$", "");
    let found = PERSON.first_from(chat, 0);
    let phone = found.as_ref().and_then(|found| found.get(1));
    phone.map_or(chat, |phone| &chat[phone.range()])
}

/// Whether the owner wants bold text and the like.
pub(super) async fn has_marks(any: &Live<'_>) -> Step<bool> {
    let read = format!("{HERE}_get_scoped_secret");
    let value: String = any.function(&read, ("PHOTON_MARKDOWN", "true")).await?;
    let value = strip(&value).to_lowercase();
    Ok(!["false", "0", "no"].contains(&&*value))
}

/// The address, when a text is only one address and the app may show it as a link with a picture.
pub(super) async fn only_a_link(any: &Live<'_>, text: &str) -> Step<Option<String>> {
    if !has_marks(any).await? {
        return Ok(None);
    }
    known_link(any, text).await
}

pub(super) async fn known_link(any: &Live<'_>, text: &str) -> Step<Option<String>> {
    match link(text) {
        Ok(address) => Ok(address.map(str::to_owned)),
        Err(ForPython) => {
            any.function(&format!("{HERE}_url_only_candidate"), [text])
                .await
        }
    }
}

/// The fields of a dictionary in Python, in one step. One that is missing is `None`.
pub(super) async fn get(thing: &Live<'_>, names: &[&str]) -> Step<Vec<Value>> {
    let same = new("itertools:repeat", [thing], json!({}));
    let read = Object::name("builtins:dict.get");
    let all = new("builtins:map", (read, same, names), json!({}));
    thing.function("builtins:list", [all]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_one_address_and_nothing_else() {
        assert_eq!(link(" https://a.b/c?d "), Ok(Some("https://a.b/c?d")));
        assert_eq!(link("HTTP://a.b"), Ok(Some("HTTP://a.b")));
        for text in [
            "",
            "see https://a.b",
            "https://a.b c",
            "https:///path",
            "ftp://a.b",
        ] {
            assert_eq!(link(text), Ok(None), "{text}");
        }
        assert_eq!(link("https://[a.b"), Err(ForPython));
    }

    #[test]
    fn a_chat_with_one_person_has_the_phone_number_as_its_key() {
        assert_eq!(key_of("any;-;+15551234567"), "+15551234567");
        assert_eq!(key_of("any;+;+15551234567"), "any;+;+15551234567");
        assert_eq!(key_of("+15551234567"), "+15551234567");
    }

    #[test]
    fn a_group_of_pictures_of_a_link_is_no_message() {
        let picture = json!({"content": {"type": "attachment", "id": "X.pluginPayloadAttachment"}});
        let group = |items: Value| json!({"type": "group", "items": items});
        assert!(is_only_pictures_of_link(&group(json!([picture, picture]))));
        let photo = json!({"content": {"type": "attachment", "name": "a.jpg"}});
        assert!(!is_only_pictures_of_link(&group(json!([picture, photo]))));
        assert!(!is_only_pictures_of_link(&group(json!([picture, {}]))));
        assert!(!is_only_pictures_of_link(&group(json!([]))));
    }
}
