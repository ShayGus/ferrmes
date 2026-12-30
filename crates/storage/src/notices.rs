//! What a person reads when `state.db` does not work: what happened, and what to do.
//!
//! The texts and the rules are from `storage_user_copy.py`, `storage_errors.py` and `storage_space.py` of Hermes (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{path::Path, sync::LazyLock};

use regex::Regex;

use crate::{
    Store,
    disk_space::no_space_at,
    error::{says_damage, says_disk_full},
    hermes_format::{is_whitespace, show_path},
    options::profile_option,
};

/// Recovery guide URL (removed per `ferrmes-mma.48`; kept empty for API compatibility).
pub const RECOVERY_GUIDE: &str = "";

const CONSEQUENCE: &str = "Sessions will not be saved until this is fixed.";
/// A network drive cannot have the write-ahead log of `SQLite`, and these are its errors.
const NETWORK_DRIVE: [&str; 3] = ["locking protocol", "not authorized", "disk i/o error"];

/// Why the file does not work, for a person and for a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageFailure {
    /// The name of Hermes for the reason.
    pub cause: &'static str,
    /// A program can show a button for it, so it never changes.
    pub code: &'static str,
    /// What happened. It starts with a small letter.
    pub what: &'static str,
    /// What to do.
    pub action: String,
}

/// The home that the texts are about.
#[derive(Clone, Debug)]
pub struct Notices<'a> {
    home: &'a Path,
    shown_home: &'a str,
    /// See [`profile_option`]. A command without it can be about another profile than the one that failed.
    option: String,
}

impl<'a> Notices<'a> {
    /// `shown_home` is the home as a person writes it, such as `~/.hermes`. This reads a small file.
    #[must_use]
    pub fn new(profile: &str, home: &'a Path, shown_home: &'a str) -> Self {
        Self {
            home,
            shown_home,
            option: profile_option(profile, Some(home)),
        }
    }

    /// Explains an error of the file. This writes a small file for a moment, to know if the disk is full.
    #[must_use]
    pub fn explain(&self, error: &str) -> StorageFailure {
        self.explain_with_probe(error, no_space_at)
    }

    fn explain_with_probe(&self, error: &str, probe: impl FnOnce(&Path) -> bool) -> StorageFailure {
        let cause = if names_index_damage(error) {
            "fts_index"
        } else {
            cause_in(error)
        };
        // On a full disk, the first open can say "disk I/O error" or "unable to open database file".
        let is_full =
            matches!(cause, "disk" | "unknown") && (says_disk_full(error) || probe(self.home));
        let cause = if is_full { "disk" } else { cause };
        let option = &self.option;
        let doctor = || format!("Run `ferrmes {option}doctor --fix` to diagnose and repair.");
        let (code, what, action) = match cause {
            _ if is_full => (
                "disk_full",
                "the disk is full",
                "Free some disk space, then try again.".to_owned(),
            ),
            "locked" => (
                "storage_locked",
                "the session database is locked by another ferrmes process",
                format!(
                    "Wait a moment and try again; if it persists, stop the other ferrmes process (`hermes \
                     {option}gateway stop`)."
                ),
            ),
            "disk" => (
                "storage_readonly",
                "the session database file is read-only or not writable",
                doctor(),
            ),
            "corrupt" => (
                "storage_corrupt",
                "the session database file is damaged",
                format!(
                    "{} Recovery: `ferrmes {option}sessions recover --source <state.db> --inspect-only`.",
                    doctor()
                ),
            ),
            "session_row_missing" => (
                "storage_session_missing",
                "this session's database row was deleted while the chat was still open and could not be recreated",
                format!("Try again; if it persists, run `ferrmes {option}doctor`."),
            ),
            "fts_index" => (
                "storage_index_corrupt",
                "the session search index is damaged (the messages themselves are intact)",
                format!(
                    "Run `ferrmes {option}doctor --fix` (or `ferrmes {option}sessions repair`) to rebuild it."
                ),
            ),
            "replaced" => (
                "storage_replaced",
                "the session database file was replaced while ferrmes was running",
                format!(
                    "Stop ferrmes (`hermes {option}gateway stop`), run `ferrmes {option}doctor`, then start it again."
                ),
            ),
            // The code of a replaced file, because programs know it. Only the text has another help.
            "deleted_wal" => (
                "storage_replaced",
                "another ferrmes process still holds an old copy of the session database's write-ahead log, so ferrmes \
                 stopped writing to keep the file safe",
                format!(
                    "Nothing is lost. Quit every ferrmes process on this profile (Desktop app, `hermes {option}gateway \
                     stop`, dashboard, cron), run `ferrmes {option}doctor` — it names any process still holding the log \
                     — then start ferrmes again. Do not run `doctor --fix` or delete any state.db files while they run."
                ),
            ),
            "compression" => (
                "storage_busy",
                "another process is compressing this session",
                "Send your message again once compression finishes.".to_owned(),
            ),
            "compression_closed" => (
                "storage_session_rotated",
                "this session was rotated by context compression",
                "Refresh the client (or start a new turn) and send your message again.".to_owned(),
            ),
            "turn_lease" => (
                "storage_busy",
                "another ferrmes process took over this session",
                "Wait for it to finish, then send your message again.".to_owned(),
            ),
            _ => (
                "storage_unavailable",
                "the session database could not be opened",
                doctor(),
            ),
        };
        StorageFailure {
            cause,
            code,
            what,
            action,
        }
    }

    /// One line for a chat about the last open that failed, see [`Store::last_open_error`]. Its start is "Hermes can't
    /// open its session history right now", if the caller has no other one. `has_details` adds a line with the error.
    #[must_use]
    pub fn store_unavailable(&self, start: Option<&str>, has_details: bool) -> String {
        self.unavailable(Store::last_open_error().as_deref(), start, has_details)
    }

    fn unavailable(&self, error: Option<&str>, start: Option<&str>, has_details: bool) -> String {
        let start = start.unwrap_or("ferrmes can't open its session history right now");
        let option = &self.option;
        let Some(error) = error else {
            return format!(
                "{start}. {CONSEQUENCE} Run `ferrmes {option}doctor` to check the storage location."
            );
        };
        let StorageFailure {
            cause,
            code,
            mut what,
            mut action,
        } = self.explain(error);
        let text = error.to_lowercase();
        // A full disk gives the same errors.
        if code != "disk_full" && NETWORK_DRIVE.iter().any(|part| text.contains(part)) {
            if cause == "unknown" {
                // The doctor cannot repair a drive.
                what = "the session database could not be opened; it may be on a network or unsupported drive";
                action = format!(
                    "Move it to a local disk (`ferrmes {option}doctor` shows where it is), then start ferrmes again."
                );
            } else {
                action.push_str(
                    " If the database lives on a network drive, move it to a local disk.",
                );
            }
        }
        let details = if has_details {
            format!("\nDetails: {}", failure_details(error))
        } else {
            String::new()
        };
        format!("{start}: {what}. {CONSEQUENCE} {action}{details}")
    }

    /// What a command says when the disk is full. `consequence` is a sentence, and `file` is the one that it could not
    /// write.
    #[must_use]
    pub fn disk_full(&self, consequence: &str, file: Option<&Path>) -> String {
        let place = file.map_or_else(
            || self.shown_home.to_owned(),
            |file| show_path(file).to_string(),
        );
        format!(
            "The disk holding {place} is full. {consequence} Free some disk space: `hermes {}worktree prune --emergency` \
             reclaims what old ferrmes worktrees hold.",
            self.option
        )
    }

    /// The person saw an answer that is not in the file. `cause` is one of [`StorageFailure`].
    #[must_use]
    pub fn unsaved_reply(&self, cause: &str) -> String {
        const LOST: &str =
            "This reply was not saved, so resuming this session later would not bring it back.";
        let Self {
            shown_home: home,
            option,
            ..
        } = self;
        // The disk can also be read-only, or the file belongs to another user.
        if cause == "disk" {
            return format!(
                "{LOST} The disk holding {home} is probably full: free some space (`hermes {option}worktree prune \
                 --emergency` reclaims what old ferrmes worktrees hold) or fix the permissions on {home}/state.db."
            );
        }
        format!(
            "{LOST} ferrmes could not write to the session history ({cause}). Run `ferrmes {option}doctor`."
        )
    }

    /// The line at the end of a chat in place of the command to go on with it, after an answer that is not in the file.
    #[must_use]
    pub fn unsaved_at_exit(&self, cause: &str) -> String {
        let (why, help) = if cause == "disk" {
            ("the disk was full", String::new())
        } else {
            (cause, format!(" Run `ferrmes {}doctor`.", self.option))
        };
        format!(
            "No resume command this time: a reply in this session was not saved ({why}), so resuming would come back \
             without it.{help}"
        )
    }

    /// Whether the disk is full, by this error or by a try. Only for a failure that surely saved nothing.
    #[must_use]
    pub fn is_out_of_space(&self, error: &str) -> bool {
        says_disk_full(error) || no_space_at(self.home)
    }
}

/// The error for a line after the text for the person. It gets one line with at most 200 characters.
#[must_use]
pub fn failure_details(error: &str) -> String {
    const LIMIT: usize = 200;
    let words = error.split(is_whitespace).filter(|word| !word.is_empty());
    let text = words.collect::<Vec<_>>().join(" ");
    if text.chars().count() <= LIMIT {
        return text;
    }
    let start: String = text.chars().take(LIMIT - 3).collect();
    format!("{}...", start.trim_end_matches(is_whitespace))
}

/// The name of Hermes for the reason that the text of an error gives. The first phrase in this order counts.
#[must_use]
pub fn cause_in(error: &str) -> &'static str {
    const PHRASES: [(&str, &str); 7] = [
        ("turn lease", "turn_lease"),
        ("closed by compression", "compression_closed"),
        ("being compressed", "compression"),
        ("compression lease", "compression"),
        ("deleted state.db-wal", "deleted_wal"),
        ("deleted state.db-shm", "deleted_wal"),
        ("was replaced underneath", "replaced"),
    ];
    let text = error.to_lowercase();
    let has = |part: &str| text.contains(part);
    if let Some((_, cause)) = PHRASES.iter().find(|(phrase, _)| has(phrase)) {
        cause
    } else if says_damage(&text) {
        // Before the disk: SQLite calls a damaged file a "disk image".
        "corrupt"
    } else if has("locked") || has("busy") {
        "locked"
    } else if has("foreign key constraint failed") {
        "session_row_missing"
    } else if says_disk_full(&text) || has("disk") || has("readonly") || has("read-only") {
        "disk"
    } else {
        "unknown"
    }
}

/// Whether the text is about damage of a search index. An error with a code says it better: see
/// [`is_index_damage`](crate::error::is_index_damage).
fn names_index_damage(error: &str) -> bool {
    static INDEX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bmessages_fts\w*").ok());
    let text = error.to_lowercase();
    INDEX.as_ref().is_some_and(|index| index.is_match(&text))
        && (says_damage(&text) || text.starts_with("fts5:") && text.contains("corrupt"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde::Deserialize;
    use serde_json::{Value, json};

    use super::*;

    // DISK-004: a full home explains ambiguous open failures, but cannot replace a known cause.
    #[test]
    fn disk_watchdog_ambiguous_open_failure_checks_for_a_full_home() {
        let home = tempfile::tempdir().unwrap();
        let notices = Notices::new("default", home.path(), "<home>");
        let expected: Value = serde_json::from_str(include_str!(
            "../../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap();
        for (error, pair) in expected["diagnosis"].as_object().unwrap() {
            assert_eq!(notices.explain(error).code, pair["room"]);
            assert_eq!(
                notices
                    .explain_with_probe(error, |path| path == home.path())
                    .code,
                pair["full"]
            );
        }
    }

    #[derive(Deserialize)]
    struct Case {
        profile: String,
        active_profile: Option<String>,
        error: Option<String>,
        start: Option<String>,
        file: Option<String>,
    }

    fn texts_for(case: &Case) -> Value {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join(".hermes");
        let (home, shown_home) = if case.profile == "default" {
            (root.clone(), "~/.hermes".to_owned())
        } else {
            let profile = &case.profile;
            (
                root.join("profiles").join(profile),
                format!("~/.hermes/profiles/{profile}"),
            )
        };
        fs::create_dir_all(&home).unwrap();
        if let Some(active) = &case.active_profile {
            fs::write(root.join("active_profile"), active).unwrap();
        }
        let notices = Notices::new(&case.profile, &home, &shown_home);
        let error = case.error.as_deref();
        let StorageFailure {
            cause,
            code,
            what,
            action,
        } = notices.explain(error.unwrap_or_default());
        json!({
            "failure": [cause, code, what, action],
            "unavailable": notices.unavailable(error, case.start.as_deref(), false),
            "with_details": notices.unavailable(error, None, true),
            "disk_full": notices.disk_full("Nothing was saved.", case.file.as_deref().map(Path::new)),
            "unsaved_reply": notices.unsaved_reply(cause),
            "unsaved_at_exit": notices.unsaved_at_exit(cause),
            "out_of_space": notices.is_out_of_space(error.unwrap_or_default()),
        })
    }

    /// DBF-007 of the port: what a person reads names the reason, the help for it and the profile that failed.
    #[test]
    fn a_person_reads_the_texts_of_hermes() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/hermes/notice_cases.json")).unwrap();
        let answers: Vec<Value> =
            serde_json::from_str(include_str!("../tests/hermes/notice_answers.json")).unwrap();
        assert_eq!(cases.len(), answers.len());
        for (case, of_hermes) in cases.iter().zip(answers) {
            assert_eq!(
                texts_for(case),
                crate::testing::apply_brand_json(of_hermes),
                "{:?}",
                case.error
            );
        }
    }
}
