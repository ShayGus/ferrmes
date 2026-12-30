//! The files with the whole text of outputs that are too long for a chat.
//!
//! Ported from Hermes Agent v1.0.8 `tools/results.py` and `session_rules/media.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashSet,
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use ferrmes_storage::{ReadOptions, Reader, StoreError, StoreOptions, os_error};
use regex::Regex;
use tracing::{debug, warn};

use crate::json_fmt::compile_regex;

pub const SPILLOVER_SUBDIR: &str = "cache/spillover";
/// The whole text of the outputs that a shortened chat had.
pub const PRUNED_SUBDIR: &str = "cache/pruned";
/// The shortest time that a file stays.
pub const SPILLOVER_MAX_AGE: Duration = Duration::from_hours(24);
/// The default of `sessions.retention_days`.
const DEFAULT_RETENTION_DAYS: f64 = 90.0;

/// The folders for long outputs in one Hermes home.
#[derive(Clone, Debug)]
pub struct Archives {
    home: PathBuf,
    max_age: Duration,
}

impl Archives {
    /// With the usual age of 90 days.
    #[must_use]
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            max_age: max_age(Some(DEFAULT_RETENTION_DAYS)),
        }
    }

    /// With the setting `sessions.retention_days`. `None` stands for a setting that is no number.
    #[must_use]
    pub fn with_retention_days(self, days: Option<f64>) -> Self {
        Self {
            max_age: max_age(days),
            ..self
        }
    }

    /// How long a file stays that no chat names.
    #[must_use]
    pub const fn max_age(&self) -> Duration {
        self.max_age
    }

    /// Writes a text and reads it back. A model gets the path only if the file has each byte.
    ///
    /// `is_new` refuses to write over an older file. The first write of this program into a home also removes its old
    /// files.
    #[must_use]
    pub fn write(
        &self,
        content: &str,
        filename: &str,
        subdir: &str,
        is_new: bool,
    ) -> Option<PathBuf> {
        let path = self.home.join(subdir).join(filename);
        let data = content.as_bytes();
        match write_and_compare(&path, data, is_new) {
            Ok(None) => {}
            Ok(Some(size)) => {
                warn!(target: "tools.results",
                    "Spillover write for {filename} is not lossless ({size} bytes on disk, expected {}, or the bytes differ) — discarding archive",
                    data.len()
                );
                drop(fs::remove_file(&path));
                return None;
            }
            Err(error) => {
                warn!(target: "tools.results", "Archive write to {subdir} failed for {filename}: {error}");
                return None;
            }
        }
        self.prune_once();
        Some(path)
    }

    /// Removes files that are older than `max_age`, or than the setting. A file that a chat in `state.db` names stays:
    /// the text there promises it to the model. Without an answer of the database, all files stay.
    #[expect(clippy::must_use_candidate, reason = "the count is for the log only")]
    pub fn clean(&self, max_age: Option<Duration>) -> usize {
        let now = SystemTime::now();
        let Some(oldest) = now.checked_sub(max_age.unwrap_or(self.max_age)) else {
            return 0;
        };
        let sweep = |subdir| self.sweep(subdir, oldest);
        [SPILLOVER_SUBDIR, PRUNED_SUBDIR].map(sweep).iter().sum()
    }

    fn sweep(&self, subdir: &str, oldest: SystemTime) -> usize {
        let Ok(entries) = fs::read_dir(self.home.join(subdir)) else {
            return 0;
        };
        let is_old = |path: &PathBuf| {
            fs::metadata(path).is_ok_and(|found| {
                found.is_file() && found.modified().is_ok_and(|written| written < oldest)
            })
        };
        let paths = entries.flatten().map(|entry| entry.path());
        let expired: Vec<_> = paths.filter(is_old).collect();
        if expired.is_empty() {
            return 0;
        }
        let Ok(named) = self.named_in_chats() else {
            return 0;
        };
        let is_named = |path: &Path| {
            path.file_name()
                .is_some_and(|name| named.contains(&format!("{subdir}/{}", name.to_string_lossy())))
        };
        let unused = expired.iter().filter(|path| !is_named(path));
        unused.filter(|path| fs::remove_file(path).is_ok()).count()
    }

    /// Each archive that a message in `state.db` names, as `cache/spillover/<name>` or `cache/pruned/<name>`.
    fn named_in_chats(&self) -> Result<HashSet<String>, StoreError> {
        let path = self.home.join("state.db");
        let mut named = HashSet::new();
        if !path.exists() {
            return Ok(named);
        }
        let reader = Reader::open(&path, &StoreOptions::default(), ReadOptions::default())?;
        reader.each_text_with_archive(|text| named.extend(archives_in(text)))?;
        Ok(named)
    }

    /// Without the gateway, nothing else removes old files.
    fn prune_once(&self) {
        static PRUNED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

        let home = fs::canonicalize(&self.home).unwrap_or_else(|_| self.home.clone());
        let mut pruned = PRUNED.lock().unwrap_or_else(PoisonError::into_inner);
        let is_first = pruned.insert(home);
        drop(pruned);
        if is_first {
            let removed = self.clean(None);
            if removed > 0 {
                debug!(target: "tools.results", "Pruned {removed} expired spillover file(s)");
            }
        }
    }
}

/// `_spillover_retention_hours`: `0` days are allowed for chats that ended, but the file of an open chat must stay.
fn max_age(days: Option<f64>) -> Duration {
    let hours = days
        .filter(|days| days.is_finite())
        .map(|days| (days * 24.0).trunc() * 3600.0);
    let age = hours.map(|seconds| Duration::try_from_secs_f64(seconds.max(0.0)));
    match age {
        Some(Ok(age)) => age.max(SPILLOVER_MAX_AGE),
        Some(Err(_)) => Duration::MAX,
        None => SPILLOVER_MAX_AGE,
    }
}

/// The size of the file if it has other data. After a failed write, only a new file goes away: an older one can be of
/// another call.
fn write_and_compare(path: &Path, data: &[u8], is_new: bool) -> Result<Option<u64>, String> {
    let for_file = |error: io::Error| os_error(&error, &[path]);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| {
            // Python names the folder that it could not make, and this can be a parent.
            let has_parent = |folder: &&Path| folder.parent().is_some_and(Path::exists);
            let refused = folder.ancestors().find(has_parent);
            os_error(&error, &[refused.unwrap_or(folder)])
        })?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true);
    if is_new {
        options.create_new(true);
    } else {
        options.create(true).truncate(true);
    }
    let mut file = options.open(path).map_err(for_file)?;
    let written = file.write_all(data);
    let written = written
        .map_err(|error| os_error(&error, &[]))
        .and_then(|()| {
            let size = fs::metadata(path).map_err(for_file)?.len();
            let is_exact = size == data.len() as u64 && fs::read(path).map_err(for_file)? == data;
            Ok((!is_exact).then_some(size))
        });
    written.inspect_err(|_| {
        if is_new && let Err(error) = fs::remove_file(path) {
            warn!(target: "tools.results", "Partial archive cleanup failed for {}: {}", path.display(), for_file(error));
        }
    })
}

/// Each archive that a text names (`archive_refs_in_text`).
pub fn archives_in(text: &str) -> impl Iterator<Item = String> {
    static NAMES: LazyLock<[(&str, Regex); 2]> = LazyLock::new(|| {
        [
            (
                SPILLOVER_SUBDIR,
                compile_regex(r"spillover(?:/|\\+)([A-Za-z0-9_.-]+)"),
            ),
            (
                PRUNED_SUBDIR,
                compile_regex(r"cache/pruned/([A-Za-z0-9_.-]+)"),
            ),
        ]
    });
    NAMES.iter().flat_map(move |(subdir, name)| {
        let names = name.captures_iter(text).filter_map(|found| found.get(1));
        names.map(move |name| format!("{subdir}/{}", name.as_str()))
    })
}
