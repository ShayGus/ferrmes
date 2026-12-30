//! Counts the repairs of a file that failed, also when the program starts again.
//!
//! Each try makes a backup of the complete file. Without an end, that would fill the disk.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::warn;

use crate::{
    StoreOptions,
    files::{beside, live::with_closed_file},
    hermes_format::{LOG, os_error, python_json, show_path},
    profile_option,
};

const MOST_ATTEMPTS: u64 = 3;

/// The file that counts. Hermes reads it too.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Attempts {
    /// The damaged file that the number is about.
    fingerprint: Option<String>,
    #[serde(rename = "failed_attempts")]
    failed: u64,
    #[serde(rename = "last_attempt")]
    last: String,
}

fn attempts_path(database: &Path) -> PathBuf {
    beside(database, ".repair-attempts.json")
}

fn read(database: &Path) -> Attempts {
    fs::read(attempts_path(database))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

pub(super) fn are_used_up(database: &Path) -> bool {
    let attempts = read(database);
    let is_same = match fingerprint(database) {
        Some(now) => attempts.fingerprint == Some(now),
        // This program has the file open, so only its size is known.
        None => database.metadata().is_ok_and(|metadata| {
            attempts
                .fingerprint
                .is_some_and(|before| before.starts_with(&format!("{}:", metadata.len())))
        }),
    };
    is_same && attempts.failed >= MOST_ATTEMPTS
}

pub(super) fn forget(database: &Path) {
    let path = attempts_path(database);
    if let Err(error) = super::remove(&path) {
        warn_of(&path, &error);
    }
}

pub(super) fn count(database: &Path) {
    let before = read(database);
    let Some(fingerprint) = fingerprint(database).or_else(|| before.fingerprint.clone()) else {
        return;
    };
    let is_same = before.fingerprint.as_ref() == Some(&fingerprint);
    let attempts = Attempts {
        failed: if is_same { before.failed + 1 } else { 1 },
        fingerprint: Some(fingerprint),
        last: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    };
    let path = attempts_path(database);
    if let Err(error) = fs::write(&path, python_json(&attempts)) {
        warn_of(&path, &error);
    }
}

fn warn_of(path: &Path, error: &io::Error) {
    let error = os_error(error, &[path]);
    warn!(target: LOG, "Could not update state.db repair ledger: {error}");
}

/// The size of the file and a hash of its start and its end. A repair changes them. `None` while this program has the file
/// open.
pub(crate) fn fingerprint(database: &Path) -> Option<String> {
    const SAMPLE: u64 = 65_536;
    with_closed_file(database, || {
        let mut file = File::open(database)?;
        let size = file.metadata()?.len();
        let mut sample = Vec::new();
        file.by_ref().take(SAMPLE).read_to_end(&mut sample)?;
        // Each write changes these two counters in the header.
        for counter in [24..28, 92..96] {
            if sample.len() >= 96
                && let Some(bytes) = sample.get_mut(counter)
            {
                bytes.fill(0);
            }
        }
        if size > SAMPLE {
            file.seek(SeekFrom::Start(size - SAMPLE))?;
            file.take(SAMPLE).read_to_end(&mut sample)?;
        }
        let hash = base16ct::lower::encode_string(&Sha256::digest(&sample));
        Ok(format!("{size}:{}", &hash[..32]))
    })
}

pub(super) fn used_up_texts(database: &Path, options: &StoreOptions) -> (String, String) {
    let profile = options.profile.as_deref();
    let profile = profile.map(|profile| profile_option(profile, options.home.as_deref()));
    let profile_prefix = profile.unwrap_or_default();
    let shown_path = show_path(database);
    let attempts = attempts_path(database);
    let attempts = show_path(attempts.file_name().unwrap_or_default());
    let build = |bin: &str| {
        let cmd = format!("{bin} {profile_prefix}");
        format!(
            "automatic repair has already failed {MOST_ATTEMPTS} times on this exact file — the corruption is beyond the \
             schema/FTS repair strategies (likely b-tree page damage). Manual recovery required: restore a backup, or salvage \
             with `{cmd}sessions recover --source {shown_path} --inspect-only`, then (if it reports recoverable) \
             `{cmd}sessions recover --source {shown_path} --output recovered-state.db` (recovery snapshots the damaged file \
             first, then runs the page-level `.recover` lane on the copy; do NOT point a raw `sqlite3` shell at the live \
             database). Delete {attempts} to force another automatic attempt."
        )
    };
    (build("ferrmes"), build("hermes"))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::{StoreError, files::live::LiveConnection};

    use super::*;

    #[test]
    fn used_up_and_store_errors_keep_hermes_log_and_ferrmes_display_with_ferrmes_path() {
        let db = Path::new("/tmp/ferrmes-data/state.db");
        let (shown, log) = used_up_texts(db, &StoreOptions::default());
        assert!(shown.contains("`ferrmes sessions recover --source /tmp/ferrmes-data/state.db"));
        assert!(!shown.contains("`hermes sessions recover"));
        assert!(log.contains("`hermes sessions recover --source /tmp/ferrmes-data/state.db"));
        assert!(!log.contains("`ferrmes sessions recover"));

        let locked = StoreError::WriteLocked {
            waited: Duration::from_secs(60),
        };
        assert!(locked.to_string().contains("another ferrmes process"));
        assert!(locked.log_message().contains("another Hermes process"));

        let damaged = StoreError::ReopenRefused(String::new(), "malformed".to_owned());
        assert!(damaged.to_string().contains("`ferrmes sessions recover"));
        assert!(damaged.log_message().contains("`hermes sessions recover"));
    }

    /// The cases of `test_state_db_repair_loop_mtime.py` about a file that this program has open.
    #[test]
    fn an_open_file_counts_under_the_same_mark() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let conn = LiveConnection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE a (b)").unwrap();
        assert_eq!(fingerprint(&path), None);
        // There is no mark yet that the number could belong to.
        count(&path);
        assert!(!attempts_path(&path).exists());
        drop(conn);

        count(&path);
        let mark = read(&path).fingerprint;
        assert_eq!(mark, fingerprint(&path));
        assert!(mark.is_some());
        let conn = LiveConnection::open(&path).unwrap();
        count(&path);
        assert!(!are_used_up(&path));
        count(&path);
        assert!(are_used_up(&path));
        assert_eq!(read(&path).fingerprint, mark);
        drop(conn);
        assert!(are_used_up(&path));
        forget(&path);
        assert!(!are_used_up(&path));
    }
}
