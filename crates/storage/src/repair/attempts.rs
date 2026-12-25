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
    hermes_format::{LOG, is_whitespace, os_error, python_json},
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

pub(super) fn used_up_text(database: &Path, options: &StoreOptions) -> String {
    let hermes = format!("hermes {}", profile_option(options));
    let shown = database.display();
    let attempts = attempts_path(database);
    let attempts = attempts.file_name().unwrap_or_default().display();
    format!(
        "automatic repair has already failed {MOST_ATTEMPTS} times on this exact file — the corruption is beyond the \
         schema/FTS repair strategies (likely b-tree page damage). Manual recovery required: restore a backup, or salvage \
         with `{hermes}sessions recover --source {shown} --inspect-only`, then (if it reports recoverable) \
         `{hermes}sessions recover --source {shown} --output recovered-state.db` (recovery snapshots the damaged file \
         first, then runs the page-level `.recover` lane on the copy; do NOT point a raw `sqlite3` shell at the live \
         database). Delete {attempts} to force another automatic attempt."
    )
}

/// The option for the profile, if a command without it would use another database.
fn profile_option(options: &StoreOptions) -> String {
    let Some(profile) = options.profile.as_deref() else {
        return String::new();
    };
    if profile != "default" {
        return format!("-p {profile} ");
    }
    let chosen = options
        .home
        .as_ref()
        .and_then(|home| fs::read_to_string(home.join("active_profile")).ok())
        .unwrap_or_default();
    let chosen = chosen.strip_prefix('\u{feff}').unwrap_or(&chosen);
    let chosen = chosen.trim_matches(is_whitespace);
    if chosen.is_empty() || chosen == "default" {
        String::new()
    } else {
        "-p default ".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use crate::files::live::LiveConnection;

    use super::*;

    /// The rules are those of `profile_cli_selector` in Hermes.
    #[test]
    fn a_command_names_the_profile_if_it_would_use_another_one() {
        let home = tempfile::tempdir().unwrap();
        let active = home.path().join("active_profile");
        let option = |profile: Option<&str>| {
            profile_option(&StoreOptions {
                profile: profile.map(str::to_owned),
                home: Some(home.path().to_owned()),
                ..StoreOptions::default()
            })
        };
        for (chosen, of_default) in [
            (None, ""),
            (Some(""), ""),
            (Some("default\n"), ""),
            (Some("\u{feff}default"), ""),
            (Some("coder\n"), "-p default "),
        ] {
            if let Some(chosen) = chosen {
                fs::write(&active, chosen).unwrap();
            }
            assert_eq!(option(Some("default")), of_default, "{chosen:?}");
            assert_eq!(option(Some("coder")), "-p coder ");
            assert_eq!(option(None), "");
        }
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
