//! The files that a client sends with a message, before the queue takes them.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    FILES_PART, capture::capture, file_error, files, files_in, invalid, lease::name_of, object,
    own, path_of, text_of, with_files,
};
use crate::gateway::{
    busy::{Step, made},
    commands::step::refusal,
    files::resolve,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Dict, HermesPath, Items, is_word},
    },
};

const IMAGE_KINDS: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const MOST_FILES: usize = 10;

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_media:sniff_image_mime",
        |call| async {
            let data = Live::argument(call, "data");
            let start = data
                .part_of("__getitem__", [made("builtins:slice", &(0, 12))])
                .await?;
            let Bytes(start) = data.function("builtins:bytes", [start]).await?;
            Ok(image_kind(&start))
        }
    )
    .keeps(&["data"]),
    plain!(
        "gateway.session_ingress_media:_admissible_mime",
        &[],
        |call, mime: Value| { mime.as_str().is_some_and(is_admissible) }
    ),
    flow!(
        "gateway.session_ingress_media:admit_attachments",
        |call, attachments: Value| async {
            if attachments.is_null() {
                return Ok(json!({}));
            }
            let near = Live::argument(call, "attachments");
            let (paths, kinds) = wanted(&attachments).ok_or_else(invalid)?;
            let folder = "gateway.platforms.base:get_image_cache_dir";
            let folder: HermesPath = near.function(folder, ()).await?;
            let checked = paths.clone();
            let is_staged = with_files(move || {
                let folder = resolve(&folder.path);
                checked
                    .iter()
                    .all(|path| path.is_absolute() && resolve(path).parent() == Some(&folder))
            });
            if !is_staged.await? {
                return Err(invalid());
            }
            admit(&near, Live::optional(call, "admitted"), paths, &kinds).await
        }
    ),
    flow!(
        "gateway.session_ingress_media:_attachment_hashes",
        |call, paths: Items<Value>| async {
            let paths = paths.0.iter().map(|path| path_of(&name_of(path))).collect();
            sums(paths).await
        }
    ),
    flow!(
        "gateway.session_ingress_media:restore_attachments",
        |call, payload: Dict| async {
            let Some(data) = payload.0.get(FILES_PART).filter(|data| !data.is_null()) else {
                return Ok(json!({}));
            };
            let near = Live::argument(call, "payload");
            let files: Value = own(&near, "restore_native_media")
                .call("", [&data["media"]])
                .await?;
            let kinds = data["media_types"].clone();
            let is_sound =
                |kind: &Value| kind.as_str().is_some_and(|kind| kind.starts_with("audio/"));
            let has_sound = kinds
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(is_sound));
            let mut restored = json!({"media_urls": files, "media_types": kinds});
            if has_sound {
                // A sound file that a person attached is a file, and not a voice message.
                restored["message_type"] =
                    json!(near.other("gateway.platforms.base:MessageType.AUDIO"));
            }
            Ok(restored)
        }
    ),
];

/// The kind of a picture, from its first 12 bytes.
fn image_kind(start: &[u8]) -> Option<&'static str> {
    if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if start.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if start.starts_with(b"GIF87a") || start.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// A picture, a sound file or a video.
fn is_admissible(kind: &str) -> bool {
    IMAGE_KINDS.contains(&kind) || kind.starts_with("audio/") || kind.starts_with("video/")
}

/// The files and their kinds, when the list of the client has the right form.
fn wanted(list: &Value) -> Option<(Vec<PathBuf>, Vec<String>)> {
    let list = list.as_array()?;
    if list.is_empty() || list.len() > MOST_FILES {
        return None;
    }
    let part = |item: &Value| {
        let kind = text_of(item, "mime").filter(|kind| is_admissible(kind))?;
        let is_whole = item.as_object().is_some_and(|item| item.len() == 2);
        Some((
            path_of(text_of(item, "path").filter(|_| is_whole)?),
            kind.to_owned(),
        ))
    };
    list.iter().map(part).collect()
}

/// The check sum of each file. `None` is a file that is not there any more.
async fn sums(paths: Vec<PathBuf>) -> Step<Vec<Option<String>>> {
    let sum = |path: PathBuf| {
        // A second name of the file would be a way to a file in another folder.
        match fs::symlink_metadata(&path) {
            Ok(known) if known.nlink() != 1 => Err(None),
            Ok(_) => files::sha256(&path).map(Some).or_else(is_gone),
            Err(error) => is_gone(error),
        }
    };
    let all = move || paths.into_iter().map(sum).collect::<Result<Vec<_>, _>>();
    with_files(all)
        .await?
        .map_err(|error| error.map_or_else(invalid, |error| file_error(&error)))
}

fn is_gone(error: io::Error) -> Result<Option<String>, Option<io::Error>> {
    if error.kind() == io::ErrorKind::NotFound {
        Ok(None)
    } else {
        Err(Some(error))
    }
}

/// The part of the row for these files. A second try of the same message gets the files of the first one.
async fn admit(
    near: &Live<'_>,
    admitted: Option<Live<'_>>,
    paths: Vec<PathBuf>,
    kinds: &[String],
) -> Step<Value> {
    let row = match admitted {
        Some(admitted) => admitted.make("", ()).await?,
        None => None,
    };
    let old: Option<Map<String, Value>> = match &row {
        Some(row) => {
            let Dict(payload) = row.call("__getitem__", ["payload"]).await?;
            object(&payload, FILES_PART).cloned()
        }
        None => None,
    };
    let sums = sums(paths.clone())
        .await
        .map_err(|error| if error.is_cancel() { error } else { invalid() })?;
    let has_kinds = |old: &Map<String, Value>| old.get("media_types") == Some(&json!(kinds));
    let files = |old: &Map<String, Value>| {
        old.get("media")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let is_retry = if sums.contains(&None) {
        let name = |path: &Path| path.file_name().map(ToOwned::to_owned);
        let old = old
            .as_ref()
            .filter(|old| has_kinds(old))
            .ok_or_else(invalid)?;
        let kept = files(old);
        let old_names = kept
            .iter()
            .map(|file| name(Path::new(text_of(file, "path").unwrap_or_default())));
        if !old_names.eq(paths.iter().map(|path| name(path))) {
            return Err(invalid());
        }
        let is_changed = |(sum, file): (&Option<String>, &Value)| {
            sum.as_deref()
                .is_some_and(|sum| text_of(file, "sha256") != Some(sum))
        };
        if sums.iter().zip(&kept).any(is_changed) {
            return Err(conflict());
        }
        true
    } else {
        // The bytes say if it is the same message, and not the name of the first file.
        old.as_ref().is_some_and(|old| {
            let kept = files(old);
            let old_sums = kept.iter().map(|file| text_of(file, "sha256"));
            has_kinds(old) && old_sums.eq(sums.iter().map(Option::as_deref))
        })
    };
    if is_retry && let (Some(row), Some(old)) = (&row, old) {
        let status: Value = row.call("__getitem__", ["status"]).await?;
        if !is_word(&status, "terminal") {
            // The turn of this row did not end, so it still needs the files.
            own(near, "restore_native_media")
                .call::<Value>("", [files(&old)])
                .await?;
        }
        return Ok(json!({FILES_PART: old}));
    }
    let media = capture(near, paths).await?;
    Ok(json!({FILES_PART: {"media": media, "media_types": kinds}}))
}

/// The refusal of a message with the number of another one.
fn conflict() -> HermesError {
    refusal("admission_conflict")
        .with("field", "request_id")
        .with(
            "detail",
            "this request id was already admitted with another payload",
        )
}

/// Both lists of files in a row. After the end of the turn they can go.
pub(super) fn all_files(payload: &Map<String, Value>) -> Vec<Value> {
    [
        files_in(payload, FILES_PART),
        files_in(payload, super::TEXT_PART),
    ]
    .concat()
}
