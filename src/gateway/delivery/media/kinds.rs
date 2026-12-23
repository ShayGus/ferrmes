//! The names for the kinds of files: `image/jpeg` in a message of an app, and `.jpg` for a file.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::Result;
use crate::gateway::{
    python::{first_letters, strip},
    rules::{Rule, live::Live},
};

/// The ending for each kind. The programs that read sound and pictures know these endings.
const ENDINGS: [(&str, &str); 16] = [
    ("image/jpeg", ".jpg"),
    ("image/png", ".png"),
    ("image/gif", ".gif"),
    ("image/webp", ".webp"),
    ("audio/ogg", ".ogg"),
    ("audio/x-opus+ogg", ".ogg"),
    ("audio/opus", ".ogg"),
    ("audio/mpeg", ".mp3"),
    ("audio/mp3", ".mp3"),
    ("audio/wav", ".wav"),
    ("audio/mp4", ".m4a"),
    ("audio/x-m4a", ".m4a"),
    ("audio/aac", ".aac"),
    ("video/mp4", ".mp4"),
    ("application/pdf", ".pdf"),
    ("application/zip", ".zip"),
];
const KINDS: [(&str, &str); 13] = [
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".png", "image/png"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
    (".ogg", "audio/ogg"),
    (".mp3", "audio/mpeg"),
    (".wav", "audio/wav"),
    (".m4a", "audio/mp4"),
    (".aac", "audio/aac"),
    (".mp4", "video/mp4"),
    (".pdf", "application/pdf"),
    (".zip", "application/zip"),
];

type Table = Option<Map<String, Value>>;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.media_cache:_normalize_mime",
        &[],
        |_call, mime: Option<String>| short(&mime.unwrap_or_default())
    ),
    flow!(
        "gateway.platforms.media_cache:ext_for_mime",
        &[],
        |call,
         mime: Option<String>,
         overrides: Table,
         use_defaults: bool,
         use_mimetypes: bool,
         fallback: Value| async {
            let any = Live::argument(call, "mime");
            let mime = short(&mime.unwrap_or_default());
            let found = ending(&any, &mime, &overrides, use_defaults, use_mimetypes).await?;
            Ok(found.map_or(fallback, Value::String))
        }
    ),
    plain!(
        "gateway.platforms.media_cache:mime_for_ext",
        &[],
        |_call, ext: Option<String>, overrides: Table, fallback: Value| {
            let ext = strip(&ext.unwrap_or_default()).to_lowercase();
            let own = own(&overrides, &ext).map(Value::String);
            own.or_else(|| known(&KINDS, &ext).map(Value::from))
                .unwrap_or(fallback)
        }
    ),
    flow!(
        "gateway.platforms.media_cache:cache_media_bytes",
        &[],
        |call,
         mime: Option<String>,
         filename_hint: Option<String>,
         kind_hint: Option<String>,
         ext_overrides: Table| async {
            let data = Live::argument(call, "data");
            let mime = short(&mime.unwrap_or_default());
            let kind = kind_hint.as_deref().unwrap_or_else(|| {
                match mime.split_once('/').map(|(kind, _)| kind) {
                    Some("image") => "image",
                    Some("audio") => "audio",
                    _ => "document",
                }
            });
            let ending = ending(&data, &mime, &ext_overrides, true, true);
            let (keep, more) = match kind {
                "image" => (
                    "gateway.platforms.base:cache_image_from_bytes",
                    ending.await?.unwrap_or_else(|| ".jpg".to_owned()),
                ),
                "audio" => (
                    "gateway.platforms.base:cache_audio_from_bytes",
                    ending.await?.unwrap_or_else(|| ".ogg".to_owned()),
                ),
                _ => {
                    let name = if let Some(name) = filename_hint.filter(|name| !name.is_empty()) {
                        name
                    } else {
                        let ending = ending.await?.unwrap_or_else(|| ".bin".to_owned());
                        let id = Uuid::new_v4().simple().to_string();
                        format!("file_{}{ending}", first_letters(&id, 8))
                    };
                    ("gateway.platforms.base:cache_document_from_bytes", name)
                }
            };
            data.function::<Value>(keep, json!([data, more])).await
        }
    )
    .keeps(&["data"]),
];

/// The kind without what comes after `;`.
fn short(mime: &str) -> String {
    strip(mime.split(';').next().unwrap_or_default()).to_lowercase()
}

fn known(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    let mut pairs = table.iter();
    pairs.find(|(from, _)| *from == name).map(|(_, to)| *to)
}

/// The word of an app for a name. It wins over the common one.
fn own(table: &Table, name: &str) -> Option<String> {
    let own = table.as_ref()?.get(name)?.as_str()?;
    (!own.is_empty()).then(|| own.to_owned())
}

async fn ending(
    any: &Live<'_>,
    mime: &str,
    more: &Table,
    with_known: bool,
    with_python: bool,
) -> Result<Option<String>> {
    if mime.is_empty() {
        return Ok(None);
    }
    if let Some(own) = own(more, mime) {
        return Ok(Some(own));
    }
    if with_known && let Some(known) = known(&ENDINGS, mime) {
        return Ok(Some(known.to_owned()));
    }
    if !with_python {
        return Ok(None);
    }
    // Python reads the list of the system.
    let found: Option<String> = any.function("mimetypes:guess_extension", [mime]).await?;
    Ok(found.filter(|ending| !ending.is_empty()))
}
