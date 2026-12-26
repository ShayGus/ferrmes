//! Names of files, and the media types that belong to them.

use super::FileKind;
use crate::python;

/// The first extension of a type is the usual one.
const DOCUMENTS: [(&str, &str); 22] = [
    (".pdf", "application/pdf"),
    (".md", "text/markdown"),
    (".txt", "text/plain"),
    (".csv", "text/csv"),
    (".log", "text/plain"),
    (".json", "application/json"),
    (".xml", "application/xml"),
    (".yaml", "application/yaml"),
    (".yml", "application/yaml"),
    (".toml", "application/toml"),
    (".ini", "text/plain"),
    (".cfg", "text/plain"),
    (".zip", "application/zip"),
    (".doc", "application/msword"),
    (".xls", "application/vnd.ms-excel"),
    (".ppt", "application/vnd.ms-powerpoint"),
    (
        ".docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        ".xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        ".pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    (".ts", "text/plain"),
    (".py", "text/plain"),
    (".sh", "text/plain"),
];
const VIDEOS: [(&str, &str); 5] = [
    (".mp4", "video/mp4"),
    (".mov", "video/quicktime"),
    (".webm", "video/webm"),
    (".mkv", "video/x-matroska"),
    (".avi", "video/x-msvideo"),
];
const IMAGES: [(&str, &str); 5] = [
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".png", "image/png"),
    (".webp", "image/webp"),
    (".gif", "image/gif"),
];
const SOUNDS: [(&str, &str); 7] = [
    (".ogg", "audio/ogg"),
    (".opus", "audio/opus"),
    (".mp3", "audio/mpeg"),
    (".m2a", "audio/mpeg"),
    (".wav", "audio/wav"),
    (".m4a", "audio/m4a"),
    (".flac", "audio/flac"),
];

pub(crate) fn document_extension(mime: &str) -> Option<&'static str> {
    DOCUMENTS
        .iter()
        .rev()
        .chain(VIDEOS.iter())
        .chain(IMAGES.iter())
        .find(|(_, value)| *value == mime)
        .map(|(ext, _)| *ext)
}

fn table(kind: FileKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        FileKind::Image => &IMAGES,
        FileKind::Audio => &SOUNDS,
        FileKind::Video => &VIDEOS,
        FileKind::Document => &DOCUMENTS,
    }
}

/// The media type of an extension, if a file of this kind can have it.
pub(crate) fn media_type(kind: FileKind, extension: &str) -> Option<&'static str> {
    let mut types = table(kind).iter();
    types
        .find(|(name, _)| *name == extension)
        .map(|(_, media_type)| *media_type)
}

/// The extension and the type for a file of this kind when its own ones do not fit.
pub(super) fn usual(kind: FileKind) -> (&'static str, &'static str) {
    table(kind).first().copied().unwrap_or_default()
}

/// The extension from the name of a file, else from its media type. Both are in small letters.
pub(super) fn extension(name: &str, media_type: &str) -> String {
    let own = extension_of(name).to_lowercase();
    if !own.is_empty() {
        return own;
    }
    // Hermes does not look for the type of a sound here.
    [FileKind::Document, FileKind::Video, FileKind::Image]
        .into_iter()
        .flat_map(table)
        .find(|(_, known)| *known == media_type)
        .map_or_else(String::new, |(extension, _)| (*extension).to_owned())
}

/// `os.path.splitext(name)[1]`. A name such as `.hidden` has no extension.
fn extension_of(name: &str) -> &str {
    let file = name.rsplit('/').next().unwrap_or_default();
    match file.rfind('.') {
        Some(dot) if !file[..dot].trim_start_matches('.').is_empty() => &file[dot..],
        _ => "",
    }
}

/// `Path(name).name`.
pub(super) fn last_part(name: &str) -> &str {
    let mut parts = name.split('/');
    parts
        .rfind(|part| !matches!(*part, "" | "."))
        .unwrap_or_default()
}

/// Puts `_` in place of each character that is unusual in a name.
pub(super) fn display_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if python::is_word(ch) || matches!(ch, '.' | '-' | ' ') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}
