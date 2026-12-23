//! Pictures and sound in a message.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};

use super::reply::WrongContent;
use crate::gateway::{
    python::{is_true, str_of, strip},
    rules::{Answer, Rule, values::Plain},
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_media_parts:normalize_image_part",
        &[],
        |call| {
            let Plain(part) = call.get("part")?;
            Some(Answer::result(
                image(part.as_object()?).map(Plain).map_err(Into::into),
            ))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_media_parts:normalize_audio_part",
        &[],
        |call| {
            let Plain(part) = call.get("part")?;
            Some(Answer::result(
                sound(part.as_object()?).map(Plain).map_err(Into::into),
            ))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_media_parts:messages_carry_audio",
        &[],
        |call| Some(have_sound(call.get::<Plain>("messages")?.0.as_array()?).into()),
    ),
];

const SOUND: &str = "input_audio";

/// The picture of a part, in the one form that the agent knows. The address is a string in the Responses API, and an
/// object in Chat Completions.
pub(super) fn image(part: &Map<String, Value>) -> Result<Value, WrongContent> {
    let source = part.get("image_url").unwrap_or_default();
    let detail = source.get("detail").or_else(|| part.get("detail"));
    let url = source
        .as_object()
        .map_or(Some(source), |source| source.get("url"));
    let url = strip(url.and_then(Value::as_str).unwrap_or_default());
    if url.is_empty() {
        let message = "Image parts must include a non-empty image URL.";
        return Err(WrongContent::new("invalid_image_url", message));
    }
    let start = url.to_lowercase();
    if start.starts_with("data:") {
        if !start.starts_with("data:image/") || !url.contains(',') {
            let message =
                "Only image data URLs are supported. Non-image data payloads are not supported.";
            return Err(WrongContent::new("unsupported_content_type", message));
        }
    } else if !start.starts_with("http://") && !start.starts_with("https://") {
        let message = "Image inputs must use http(s) URLs or data:image/... URLs.";
        return Err(WrongContent::new("invalid_image_url", message));
    }
    let mut result = json!({"type": "image_url", "image_url": {"url": url}});
    match detail {
        None | Some(Value::Null) => {}
        Some(Value::String(detail)) if !strip(detail).is_empty() => {
            result["image_url"]["detail"] = strip(detail).into();
        }
        Some(_) => {
            let message = "Image detail must be a non-empty string when provided.";
            return Err(WrongContent::new("invalid_content_part", message));
        }
    }
    Ok(result)
}

/// The sound of a part, in the form of Chat Completions. The Responses API sends it as a `data:` address.
pub(super) fn sound(part: &Map<String, Value>) -> Result<Value, WrongContent> {
    let get = |name| part.get(name).unwrap_or_default();
    let not_supported = |message| WrongContent::new("unsupported_content_type", message);
    let wrong = |message| WrongContent::new("invalid_content_part", message);
    if is_true(get("file_id")) {
        let message = "Audio file_id references are not supported; send the clip inline.";
        return Err(not_supported(message));
    }
    let url = strip(get("audio_url").as_str().unwrap_or_default());
    let (data, format) = if let Some(sound) = get(SOUND).as_object() {
        let format = sound.get("format").filter(|format| is_true(format));
        let format = match strip(&format.map_or_default(str_of).to_lowercase()) {
            "wav" => Some("wav"),
            "mp3" => Some("mp3"),
            _ => None,
        };
        (sound.get("data").and_then(Value::as_str), format)
    } else if url.to_lowercase().starts_with("data:") {
        let (head, data) = url.split_once(',').unwrap_or((url, ""));
        let head = head.to_lowercase();
        let kind = head["data:".len()..].split(';').next();
        let format = match kind.map(strip) {
            _ if !head.contains(";base64") => None,
            Some("audio/wav" | "audio/x-wav" | "audio/wave") => Some("wav"),
            Some("audio/mpeg" | "audio/mp3") => Some("mp3"),
            _ => None,
        };
        (Some(data), format)
    } else {
        return Err(wrong(
            "Audio parts must carry input_audio {data, format} or a base64 audio_url data URL.",
        ));
    };
    let format = format.ok_or_else(|| not_supported("Audio must be wav or mp3."))?;
    let data = strip(data.unwrap_or_default());
    if data.is_empty() {
        return Err(wrong("Audio parts must include non-empty base64 data."));
    }
    if STANDARD.decode(data).is_err() {
        return Err(wrong("Audio data must be valid base64."));
    }
    Ok(json!({"type": SOUND, SOUND: {"data": data, "format": format}}))
}

pub(super) fn have_sound(messages: &[Value]) -> bool {
    let is_sound = |part: &Value| part.get("type").is_some_and(|kind| kind == SOUND);
    messages.iter().any(|message| {
        let parts = message.get("content").and_then(Value::as_array);
        parts.is_some_and(|parts| parts.iter().any(is_sound))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(value: &Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn a_picture_has_one_form() {
        let responses = json!({"image_url": " https://a/b.png ", "detail": "low"});
        let chat =
            json!({"image_url": {"url": "https://a/b.png", "detail": " low"}, "detail": "high"});
        let expected =
            json!({"type": "image_url", "image_url": {"url": "https://a/b.png", "detail": "low"}});
        assert_eq!(image(&part(&responses)), Ok(expected.clone()));
        assert_eq!(image(&part(&chat)), Ok(expected));
        for wrong in [
            "file:///etc/passwd",
            "data:text/plain,a",
            "data:image/png",
            "",
        ] {
            assert!(
                image(&part(&json!({"image_url": wrong}))).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_sound_has_one_form() {
        let expected = json!({"type": SOUND, SOUND: {"data": "AAAA", "format": "mp3"}});
        let chat = json!({SOUND: {"data": "AAAA", "format": "MP3"}});
        let responses = json!({"audio_url": "data:audio/mpeg;base64,AAAA"});
        assert_eq!(sound(&part(&chat)), Ok(expected.clone()));
        assert_eq!(sound(&part(&responses)), Ok(expected));
        for wrong in [
            "data:audio/mpeg,AAAA",
            "data:audio/ogg;base64,AAAA",
            "data:audio/wav;base64,A",
        ] {
            assert!(
                sound(&part(&json!({"audio_url": wrong}))).is_err(),
                "{wrong}"
            );
        }
    }
}
