//! What the file operations give back (`tools/builtin/files/models.py`). The order of the keys is part of the answer.

use serde_json::{Map, Value};

use crate::python::shown;

/// The whole text of a file, for an edit.
#[derive(Debug, Default)]
pub(crate) struct RawFile {
    /// Without the mark for the byte order. For a picture, it is empty.
    pub(crate) content: String,
    /// The hash of the bytes. A picture has none.
    pub(crate) sha256: Option<String>,
}

/// Why a file was not read. Only [`Missing`](FailureKind::Missing) says that the path is free.
#[derive(Debug)]
pub(crate) struct ReadFailure {
    pub(crate) message: String,
    pub(crate) kind: FailureKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureKind {
    Missing,
    TooLarge,
    Other,
}

impl ReadFailure {
    pub(crate) fn other(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: FailureKind::Other,
        }
    }
}

/// `WriteResult` of a write that worked.
#[derive(Debug, Default)]
pub(crate) struct Written {
    pub(crate) bytes: usize,
    pub(crate) dirs_created: bool,
    /// Nothing if the file could not be read back.
    pub(crate) verified: Option<bool>,
    pub(crate) sha256: String,
    pub(crate) lint: Map<String, Value>,
}

impl Written {
    pub(crate) fn into_map(self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("bytes_written".to_owned(), self.bytes.into());
        map.insert("dirs_created".to_owned(), self.dirs_created.into());
        if let Some(verified) = self.verified {
            map.insert("verified".to_owned(), verified.into());
        }
        map.insert("lint".to_owned(), self.lint.into());
        map
    }
}

/// `WriteResult(error=…)`
pub(crate) fn failed_write(error: &str) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("bytes_written".to_owned(), 0.into());
    map.insert("dirs_created".to_owned(), false.into());
    map.insert("error".to_owned(), shown(error).into());
    map
}

/// One file that an edit wrote: the hash of the bytes that it read and the hash of the bytes that it wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WriteRecord {
    pub(crate) path: String,
    /// Empty when the edit created the file. Nothing when it is not known.
    pub(crate) read_sha256: Option<String>,
    pub(crate) written_sha256: String,
}

#[derive(Debug, Default)]
pub(crate) struct PatchResult {
    pub(crate) success: bool,
    /// The edit was in the file before. Nothing was written, and `note` says why.
    pub(crate) no_change: bool,
    pub(crate) note: Option<String>,
    pub(crate) diff: String,
    pub(crate) files_modified: Vec<String>,
    pub(crate) files_created: Vec<String>,
    pub(crate) files_deleted: Vec<String>,
    pub(crate) lint: Map<String, Value>,
    pub(crate) error: Option<String>,
    pub(crate) writes: Vec<WriteRecord>,
}

impl PatchResult {
    pub(crate) fn failed(error: impl Into<String>) -> Self {
        Self {
            error: Some(error.into()),
            ..Self::default()
        }
    }

    pub(crate) fn into_map(self) -> Map<String, Value> {
        let mut map = Map::new();
        let mut put = |key: &str, value: Value| {
            let is_empty = match &value {
                Value::String(text) => text.is_empty(),
                Value::Array(items) => items.is_empty(),
                Value::Object(fields) => fields.is_empty(),
                _ => false,
            };
            if !is_empty {
                map.insert(key.to_owned(), value);
            }
        };
        put("success", self.success.into());
        if self.no_change {
            put("no_change", true.into());
        }
        put("note", self.note.unwrap_or_default().into());
        put("diff", shown(&self.diff).into());
        let paths = |paths: &[String]| paths.iter().map(|path| shown(path)).collect();
        put("files_modified", paths(&self.files_modified));
        put("files_created", paths(&self.files_created));
        put("files_deleted", paths(&self.files_deleted));
        put("lint", self.lint.into());
        put("error", shown(&self.error.unwrap_or_default()).into());
        map
    }
}
