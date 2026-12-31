//! The pause of all new work: the file `ESTOP` in the home of the profile or in the root home.
//!
//! Ported from `agent/estop.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    fs,
    io::ErrorKind::{NotADirectory, NotFound},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};
use tracing::warn;

use crate::gateway::root_of;

const FILE: &str = "ESTOP";
const OFF: [&str; 4] = ["off", "resume", "stop", "disengage"];
/// Whether the log already has the reason why the file cannot be looked at.
static IS_WARNED: AtomicBool = AtomicBool::new(false);

/// The reason that a person gave, if they gave one.
pub(super) struct Paused(Option<String>);

impl Paused {
    /// `None`: new work may start. It reads files.
    pub(super) fn of(home: &Path) -> Option<Self> {
        let present: Vec<PathBuf> = files(home)
            .into_iter()
            .filter(|path| is_present(path))
            .collect();
        if present.is_empty() {
            return None;
        }
        let states = present.iter().filter_map(|path| {
            let text = fs::read_to_string(path).ok()?;
            let state: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
            state.is_object().then_some(state)
        });
        let state = states.take(1).next().unwrap_or_default();
        let reason = state["reason"].as_str().filter(|reason| !reason.is_empty());
        Some(Self(reason.map(str::to_owned)))
    }

    /// The answer to a message that would start new work.
    pub(super) fn notice(&self) -> String {
        let reason = self.0.as_ref();
        let reason = reason.map_or_default(|reason| format!(" ({reason})"));
        format!(
            "⏸️ ferrmes is paused{reason}. New work is on hold; send `/pause off` to pick things back up."
        )
    }
}

/// `/pause`, `/pause <reason>` and `/pause off`. It reads and writes files.
pub(super) fn command(home: &Path, args: &str) -> String {
    let suffix = |reason: &str| format!(" (reason: {reason})");
    let args = args.trim();
    if OFF.contains(&&*args.to_lowercase()) {
        // `filter` before `count` goes over every file. A search that ends at the first one leaves the others.
        let gone = files(home).into_iter();
        let gone = gone.filter(|path| fs::remove_file(path).is_ok()).count();
        return if gone > 0 {
            "▶️ Resumed — new work is accepted again.".to_owned()
        } else {
            "ferrmes wasn't paused.".to_owned()
        };
    }
    if args.is_empty()
        && let Some(Paused(reason)) = Paused::of(home)
    {
        let suffix = reason.map_or_default(|reason| suffix(&reason));
        return format!("⏸️ ferrmes is already paused{suffix}. Use `/pause off` to resume.");
    }
    engage(home, args);
    let suffix = if args.is_empty() {
        String::new()
    } else {
        suffix(args)
    };
    format!(
        "⏸️ Paused{suffix}. New cron/kanban/gateway work is on hold; in-flight work finishes normally. Use `/pause off` \
         to resume."
    )
}

fn engage(home: &Path, reason: &str) {
    let path = home.join(FILE);
    let reason = (!reason.is_empty()).then_some(reason);
    let when = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false);
    let state = json!({"engaged_at": when, "reason": reason});
    let text = format!("{state:#}\n");
    let written = fs::create_dir_all(home).and_then(|()| fs::write(&path, text));
    if written.is_err() {
        // An empty file pauses too.
        fs::File::options()
            .create(true)
            .append(true)
            .open(&path)
            .ok();
    }
}

/// The file of the profile, then the one that counts for all profiles.
fn files(home: &Path) -> Vec<PathBuf> {
    let root = root_of(home);
    let whole = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let is_other = whole(&root) != whole(home);
    let mut files = vec![home.join(FILE)];
    files.extend(is_other.then(|| root.join(FILE)));
    files
}

/// A file that cannot be looked at counts as there, so a problem with the disk starts no work.
fn is_present(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(_) => {}
        Err(problem) if [NotFound, NotADirectory].contains(&problem.kind()) => {
            IS_WARNED.store(false, Relaxed);
            return false;
        }
        Err(problem) => {
            if !IS_WARNED.swap(true, Relaxed) {
                warn!(
                    target: "agent.estop",
                    "Cannot check pause sentinel {} ({problem}); treating Hermes as paused",
                    path.display()
                );
            }
            return true;
        }
    }
    IS_WARNED.store(false, Relaxed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/pause` of Hermes: `tests/agent/test_estop.py` has these cases.
    #[test]
    fn a_pause_holds_until_it_is_lifted() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        assert!(Paused::of(home).is_none());
        assert_eq!(command(home, "off"), "ferrmes wasn't paused.");
        assert_eq!(
            command(home, "deploy"),
            "⏸️ Paused (reason: deploy). New cron/kanban/gateway work is on hold; in-flight work finishes normally. Use \
             `/pause off` to resume."
        );
        assert_eq!(
            command(home, ""),
            "⏸️ ferrmes is already paused (reason: deploy). Use `/pause off` to resume."
        );
        assert_eq!(
            Paused::of(home).unwrap().notice(),
            "⏸️ ferrmes is paused (deploy). New work is on hold; send `/pause off` to pick things back up."
        );
        assert_eq!(
            command(home, "OFF"),
            "▶️ Resumed — new work is accepted again."
        );
        assert!(Paused::of(home).is_none());
    }

    /// `engage` of `agent/estop.py` makes the folder.
    #[test]
    fn a_pause_makes_a_home_that_is_not_there() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("new");
        command(&home, "deploy");
        assert_eq!(Paused::of(&home).unwrap().0.as_deref(), Some("deploy"));
    }

    #[test]
    fn a_file_without_a_reason_pauses_too() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "").unwrap();
        assert_eq!(
            Paused::of(folder.path()).unwrap().notice(),
            "⏸️ ferrmes is paused. New work is on hold; send `/pause off` to pick things back up."
        );
    }

    #[test]
    fn a_profile_obeys_the_file_of_the_root_home() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("profiles").join("work");
        fs::create_dir_all(&home).unwrap();
        fs::write(folder.path().join(FILE), r#"{"reason": "all"}"#).unwrap();
        assert_eq!(Paused::of(&home).unwrap().0.as_deref(), Some("all"));
        engage(&home, "mine");
        assert_eq!(Paused::of(&home).unwrap().0.as_deref(), Some("mine"));
        assert_eq!(
            command(&home, "resume"),
            "▶️ Resumed — new work is accepted again."
        );
        assert!(Paused::of(&home).is_none());
    }
}
