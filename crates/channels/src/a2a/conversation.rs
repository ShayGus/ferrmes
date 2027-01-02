//! Profile-local A2A transcripts, durable owner stamps and audit records.
//! See test-kit/HERMES-LICENSE.
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_storage::make_profile_dir;
use ferrmes_types::{Json, JsonError};
use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{A2aChannel, LOG, protocol::Identity};
use crate::{python, text::first_characters, wire_json};

const UNAVAILABLE: &str =
    "This conversation is unavailable right now. Omit contextId to start a new one.";
const TAKEN: &str =
    "This contextId belongs to another client. Omit contextId to start a new conversation.";

pub(super) fn safe(context: &str) -> bool {
    context
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn owner(path: &Path, context: &str) -> io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    for line in BufReader::new(file).lines() {
        let line = line?;
        let line = line.strip_prefix('\u{feff}').unwrap_or(&line);
        let entry = match Json::parse(line) {
            Ok(row) => row,
            Err(JsonError::Syntax { .. }) if !line.starts_with("{\"owner\": ") => continue,
            Err(_) => return Err(io::ErrorKind::InvalidData.into()),
        };
        if let Some(peer) = entry.get("owner") {
            if entry
                .get("context_id")
                .and_then(|id| id.to_text())
                .is_none_or(|id| id.as_str().ok() != Some(context))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return peer
                .to_text()
                .and_then(|s| s.into_string().ok())
                .map(Some)
                .ok_or_else(|| io::ErrorKind::InvalidData.into());
        }
    }
    Ok(None)
}

/// `protocol._log_entries` skips individual syntax errors. A decoding error or
/// a number beyond Python's integer limit invalidates the entire read, even
/// when the requested input appeared before that error.
fn messages(path: &Path) -> Vec<Json> {
    let Ok(raw) = fs::read_to_string(path) else {
        // load_conversation returns an empty history on OSError or ValueError.
        return Vec::new();
    };
    let mut rows = Vec::new();
    for line in python::lines(raw.strip_prefix('\u{feff}').unwrap_or(&raw)) {
        match Json::parse(line) {
            Ok(row) if row.get("role").is_some() => rows.push(row),
            Ok(_) | Err(JsonError::Syntax { .. }) => (),
            Err(JsonError::TooManyDigits(_) | JsonError::NotText | JsonError::NoText) => {
                return Vec::new();
            }
        }
    }
    rows
}

impl A2aChannel {
    /// Load the last `limit` messages from a profile's transcript, preserving
    /// unusual JSON. Zero reads all messages. A negative limit skips that
    /// many at the start, following Python's `rows[-limit:]` slice.
    ///
    /// # Errors
    /// The blocking reader could not finish. Missing and unreadable histories
    /// are empty as in Hermes.
    pub async fn load_conversation(&self, context: &str, limit: i64) -> io::Result<Vec<Json>> {
        // A historical file name may contain non-ASCII letters and digits.
        // Live task admission checks the stricter ASCII-only rule separately.
        let path = self.core.files.path(context);
        spawn_blocking(move || {
            let mut rows = messages(&path);
            let count = usize::try_from(limit.unsigned_abs()).unwrap_or(usize::MAX);
            let start = match limit {
                0 => 0,
                ..0 => count.min(rows.len()),
                _ => rows.len().saturating_sub(count),
            };
            rows.drain(..start);
            rows
        })
        .await
        .map_err(io::Error::other)
    }

    /// List the sorted stems of the profile's conversation files.
    ///
    /// # Errors
    /// The blocking directory worker could not finish.
    pub async fn list_conversations(&self) -> io::Result<Vec<OsString>> {
        let directory = self.core.files.home.join("a2a_conversations");
        spawn_blocking(move || {
            // pathlib.glob ignores directory scan errors and also includes
            // entries with a leading dot.
            let Ok(entries) = fs::read_dir(directory) else {
                return Vec::new();
            };
            let mut stems: Vec<_> = entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name();
                    if !name.as_encoded_bytes().ends_with(b".jsonl") {
                        return None;
                    }
                    Path::new(&name).file_stem().map(OsString::from)
                })
                .collect();
            stems.sort_unstable();
            stems
        })
        .await
        .map_err(io::Error::other)
    }
}

pub(super) struct Conversations {
    home: PathBuf,
    owners: Mutex<IndexMap<String, String>>,
}

impl Conversations {
    pub(super) fn new(home: PathBuf) -> Self {
        Self {
            home,
            owners: Mutex::default(),
        }
    }
    fn path(&self, context: &str) -> PathBuf {
        let stem: String = context
            .chars()
            .filter(|&c| python::is_word(c) || c == '-')
            .collect();
        let stem = if stem.is_empty() {
            "default"
        } else {
            stem.as_str()
        };
        self.home
            .join("a2a_conversations")
            .join(format!("{stem}.jsonl"))
    }
    pub(super) fn logged(&self, context: &str, input: &str) -> bool {
        messages(&self.path(context)).iter().any(|row| {
            row.get("input_id")
                .and_then(|v| v.to_text())
                .is_some_and(|id| id.as_str().ok() == Some(input))
        })
    }

    fn append(&self, path: &Path, entry: &Value, stamp: bool) -> io::Result<()> {
        let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        make_profile_dir(folder, Some(&self.home)).map_err(io::Error::other)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(stamp)
            .open(path)?;
        let mut line = wire_json::utf8(entry, false);
        if stamp && file.seek(SeekFrom::End(0))? > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                line.insert(0, '\n');
            }
        }
        line.push('\n');
        file.write_all(line.as_bytes())?;
        if stamp {
            file.sync_all()?;
        }
        Ok(())
    }

    fn claim(&self, context: &str, peer: &str, record: bool, now: f64) -> io::Result<bool> {
        let mut owners = self.owners.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.path(context);
        let held = if let Some(cached) = owners.shift_remove(context) {
            cached
        } else if let Some(existing) = owner(&path, context)? {
            existing
        } else {
            if record {
                self.append(
                    &path,
                    &json!({"owner":peer,"context_id":context,"ts":now}),
                    true,
                )?;
            }
            peer.to_owned()
        };
        let allowed = held == peer;
        owners.insert(context.to_owned(), held);
        if owners.len() > 10_000 {
            owners.shift_remove_index(0);
        }
        Ok(allowed)
    }

    /// A named peer may enter the task store only after an owner record has
    /// been synced to disk. Transcript writes below are best effort in Hermes.
    pub(super) async fn admit(
        self: &Arc<Self>,
        context: &str,
        peer: &str,
        record: bool,
        now: f64,
        input: Option<&str>,
    ) -> Result<bool, &'static str> {
        let files = Arc::clone(self);
        let (id, owner, input) = (
            context.to_owned(),
            peer.to_owned(),
            input.map(str::to_owned),
        );
        let check = spawn_blocking(move || {
            let permitted = files.claim(&id, &owner, record, now)?;
            Ok::<_, io::Error>((
                permitted,
                permitted && input.is_some_and(|key| files.logged(&id, &key)),
            ))
        })
        .await;
        match check {
            Ok(Ok((true, seen))) => Ok(seen),
            Ok(Ok((false, _))) => Err(TAKEN),
            _ => {
                warn!(target:LOG,"A2A: owner of context {context} unreadable or unrecordable; refusing");
                Err(UNAVAILABLE)
            }
        }
    }

    pub(super) async fn record(
        self: &Arc<Self>,
        id: &Identity,
        peer: &str,
        now: f64,
        text: &str,
        direction: Direction<'_>,
    ) {
        let inbound = matches!(direction, Direction::In { .. });
        let way = if inbound { "inbound" } else { "outbound" };
        let role = if inbound { "user" } else { "agent" };
        let audit = json!({"ts":now,"direction":way,"peer":peer,"task_id":id.task,"summary":first_characters(text,500)});
        let mut row = json!({"ts":now,"role":role,"text":text,"task_id":id.task});
        if let Direction::In {
            input: Some(key), ..
        } = direction
        {
            row["input_id"] = json!(key);
        }
        let omit = matches!(direction, Direction::In { retry: true, .. });
        let path = self.path(&id.context);
        let files = Arc::clone(self);
        if let Err(error) = spawn_blocking(move || {
            let record = || {
                if !omit {
                    drop(files.append(&path, &row, false));
                }
            };
            if !inbound {
                record();
            }
            if let Err(error) = files.append(&files.home.join("a2a_audit.jsonl"), &audit, false) {
                debug!(target:super::security::LOG,"A2A: audit write failed: {error}");
            }
            if inbound {
                record();
            }
        })
        .await
        {
            debug!(target:super::security::LOG,"A2A: audit write failed: {error}");
        }
    }
}

pub(super) enum Direction<'a> {
    In { input: Option<&'a str>, retry: bool },
    Out,
}
