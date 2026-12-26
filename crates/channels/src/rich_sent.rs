//! Profile-local index of sent text and media for platforms that omit them
//! from quoted replies. Like `gateway/rich_sent_store.py`, a failed write never
//! invalidates a delivery that the vendor has already accepted.

#[cfg(test)]
mod tests;

use std::{
    ffi::OsString,
    fmt::Write as _,
    fs::{self, Permissions},
    io,
    os::unix::{
        ffi::{OsStrExt as _, OsStringExt as _},
        fs::PermissionsExt as _,
    },
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use indexmap::IndexMap;
use rustpython_wtf8::Wtf8Buf;
use serde::Deserialize;
use serde_json::value::{RawValue, to_raw_value};
use tokio::task::spawn_blocking;

use crate::{Attachment, text::first_characters, wire_json};

// Keep the original bytes of unknown fields, including escaped Unix file names.
// The store uses the same insertion order as a Python dict.
type Object = IndexMap<String, Box<RawValue>>;

const MAX_ENTRIES: usize = 1_000;
const MAX_CHARACTERS: usize = 2_000;
/// One lock also protects separate adapter instances sharing a profile.
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Clone)]
pub(crate) struct SentIndex {
    path: PathBuf,
    now: fn() -> i64,
}

impl SentIndex {
    pub(crate) fn new(home: impl Into<PathBuf>) -> Self {
        Self {
            path: home.into().join("state/rich_sent_index.json"),
            now: || chrono::Utc::now().timestamp(),
        }
    }

    pub(crate) async fn record(&self, chat: &str, message: &str, text: &str) -> bool {
        if text.is_empty() {
            return true;
        }
        self.update(
            chat,
            message,
            "t",
            to_raw_value(first_characters(text, MAX_CHARACTERS)),
        )
        .await
    }

    pub(crate) async fn record_media(&self, chat: &str, message: &str, files: &[Attachment]) {
        if files.is_empty() {
            return;
        }
        let pairs = files
            .iter()
            .filter(|file| !file.path.as_os_str().is_empty())
            .map(|file| Ok((file_path(&file.path)?, file.media_type.as_str())))
            .collect::<serde_json::Result<Vec<_>>>()
            .and_then(|pairs| fragment(&pairs));
        // Hermes reports write success only for the text operation.
        self.update(chat, message, "m", pairs).await;
    }

    async fn update(
        &self,
        chat: &str,
        message: &str,
        field: &'static str,
        value: serde_json::Result<Box<RawValue>>,
    ) -> bool {
        let Ok(value) = value else { return false };
        let path = self.path.clone();
        let key = format!("{chat}:{message}");
        let now = self.now;
        spawn_blocking(move || {
            let _exclusive = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
            let mut data = read(&path);
            let mut entry = entry(&data, &key);
            entry.insert(field.to_owned(), value);
            let Ok(ts) = to_raw_value(&now()) else {
                return false;
            };
            entry.insert("ts".to_owned(), ts);
            let Ok(updated) = fragment(&entry) else {
                return false;
            };
            data.insert(key, updated);
            trim(&mut data) && save(&path, &data).is_ok()
        })
        .await
        .is_ok_and(|saved| saved)
    }

    pub(crate) async fn lookup(&self, chat: &str, message: &str) -> Option<String> {
        let path = self.path.clone();
        let key = format!("{chat}:{message}");
        spawn_blocking(move || {
            let entry = entry(&read(&path), &key);
            let text = serde_json::from_str::<String>(entry.get("t")?.get()).ok()?;
            (!text.is_empty()).then_some(text)
        })
        .await
        .ok()
        .flatten()
    }

    pub(crate) async fn lookup_media(&self, chat: &str, message: &str) -> Vec<Attachment> {
        let path = self.path.clone();
        let key = format!("{chat}:{message}");
        spawn_blocking(move || {
            let data = entry(&read(&path), &key);
            let Some(pairs) = data
                .get("m")
                .and_then(|raw| serde_json::from_str::<Vec<&RawValue>>(raw.get()).ok())
            else {
                return Vec::new();
            };
            pairs
                .into_iter()
                .filter_map(|pair| {
                    let (name, kind): (&RawValue, String) =
                        serde_json::from_str(pair.get()).ok()?;
                    let path = path_from(name)?;
                    path.is_file().then(|| Attachment::new(path, kind))
                })
                .collect()
        })
        .await
        .unwrap_or_default()
    }
}

fn fragment(value: &impl serde::Serialize) -> serde_json::Result<Box<RawValue>> {
    let mut bytes = Vec::new();
    wire_json::write_spaced(&mut bytes, value, false)?;
    serde_json::from_slice(&bytes)
}

fn entry(data: &Object, key: &str) -> Object {
    data.get(key)
        .and_then(|value| serde_json::from_str(value.get()).ok())
        .unwrap_or_default()
}

/// The Python helper deliberately treats a missing, invalid or unreadable
/// index as empty. Other metadata on valid entries survives every update.
fn read(path: &Path) -> Object {
    let Ok(text) = fs::read_to_string(path) else {
        return Object::default();
    };
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).unwrap_or_default()
}

fn trim(data: &mut Object) -> bool {
    #[derive(Deserialize)]
    struct Stamp {
        #[serde(default)]
        ts: i64,
    }
    if data.len() <= MAX_ENTRIES {
        return true;
    }
    let mut entries = Vec::with_capacity(data.len());
    for (key, value) in data.iter() {
        let Ok(stamp) = serde_json::from_str::<Stamp>(value.get()) else {
            return false;
        };
        entries.push((stamp.ts, key.clone()));
    }
    // Stable order breaks ties just as Python's sorted() does.
    entries.sort_by_key(|(timestamp, _)| *timestamp);
    let excess = entries.len() - MAX_ENTRIES;
    for (_, key) in entries.into_iter().take(excess) {
        data.shift_remove(&key);
    }
    true
}

fn save(path: &Path, data: &Object) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    ferrmes_storage::make_profile_dir(parent, parent.parent()).map_err(io::Error::other)?;
    let target = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let previous = match fs::metadata(&target) {
        Ok(info) => Some(info),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut builder = tempfile::Builder::new();
    builder.prefix(".rich_sent_index_").suffix(".tmp");
    if previous.is_none() {
        builder.permissions(Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(parent)?;
    if let Some(meta) = previous {
        use std::os::unix::fs::{MetadataExt as _, fchown};
        let _ = fchown(temp.as_file(), Some(meta.uid()), Some(meta.gid()));
        temp.as_file().set_permissions(meta.permissions())?;
    }
    // atomic_json_write retries the entire object with ensure_ascii=True
    // when an undecodable byte in a file name prevents UTF-8 output.
    let ascii = data.values().any(|raw| {
        raw.get().contains("\\ud") && serde_json::from_str::<serde_json::Value>(raw.get()).is_err()
    });
    wire_json::write_spaced(temp.as_file_mut(), data, ascii)?;
    temp.as_file().sync_all()?;
    crate::atomic::replace(temp, &target)?;
    Ok(())
}

/// Python represents each undecodable byte in a file name by a low surrogate.
fn file_path(path: &Path) -> serde_json::Result<Box<RawValue>> {
    if let Some(text) = path.to_str() {
        return to_raw_value(text);
    }
    let mut text = String::from("\"");
    for chunk in path.as_os_str().as_bytes().utf8_chunks() {
        let quoted = serde_json::to_string(chunk.valid())?;
        text.push_str(&quoted[1..quoted.len() - 1]);
        for byte in chunk.invalid() {
            let written = write!(text, "\\udc{byte:02x}");
            debug_assert!(written.is_ok());
        }
    }
    text.push('"');
    RawValue::from_string(text)
}

fn path_from(name: &RawValue) -> Option<PathBuf> {
    // serde_json's byte visitor preserves lone surrogate halves as WTF-8.
    struct Bytes;
    impl serde::de::Visitor<'_> for Bytes {
        type Value = Vec<u8>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a file name")
        }
        fn visit_bytes<E>(self, bytes: &[u8]) -> Result<Self::Value, E> {
            Ok(bytes.to_vec())
        }
    }
    use serde::Deserializer as _;
    let raw = serde_json::Deserializer::from_str(name.get())
        .deserialize_bytes(Bytes)
        .ok()?;
    let text = Wtf8Buf::from_bytes(raw).ok()?;
    let mut bytes = Vec::new();
    for decoded in char::decode_utf16(text.encode_wide()) {
        match decoded {
            Ok(ch) => bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(e) if (0xdc80..=0xdcff).contains(&e.unpaired_surrogate()) => {
                bytes.push(e.unpaired_surrogate().to_le_bytes()[0]);
            }
            Err(_) => return None,
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}
