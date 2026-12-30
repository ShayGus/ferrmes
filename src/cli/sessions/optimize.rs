//! `hermes sessions optimize` and `hermes sessions optimize-storage`.

use std::{fs, ops::ControlFlow, path::Path, sync::Mutex};

use ferrmes_storage::{FileSize, RenewalStep, Store, Unfinished};

use super::Arguments;
use crate::{
    cli::terminal::{Question, Terminal, with_commas},
    gateway::CommandHome,
};

const MB: f64 = 1024.0 * 1024.0;

pub(super) fn run(home: &CommandHome, arguments: &Arguments) -> u8 {
    super::with_store(home, "optimize", arguments.has("--force"), |mut store| {
        let path = home.store_path();
        let before = file_size(&path);
        println!("Optimizing session store (FTS merge + VACUUM)…");
        match store.compact() {
            Ok(indexes) => println!("Optimized {indexes} FTS index(es)."),
            Err(error) => {
                println!("Error: optimization failed: {error}");
                return 1;
            }
        }
        show_change(&store, &path, before, "");
        0
    })
}

/// The exit code when there is nothing to do, or when nobody can say it.
fn end_without_work(store: &Store) -> Option<u8> {
    match store.can_renew_search_index() {
        Ok(true) => None,
        Ok(false) => {
            println!("Search index is already on the compact layout — nothing to do.");
            Some(0)
        }
        Err(error) => Some(super::fail(&error)),
    }
}

pub(super) fn run_storage(home: &CommandHome, arguments: &Arguments, terminal: &Terminal) -> u8 {
    let command = "optimize-storage";
    super::with_store(home, command, arguments.has("--force"), |mut store| {
        if let Some(code) = end_without_work(&store) {
            return code;
        }
        let path = home.store_path();
        let before = file_size(&path);
        let makes_smaller = !arguments.has("--no-vacuum");
        if let Err(code) = check_space(&path, before, makes_smaller) {
            return code;
        }
        if !arguments.has("--yes") {
            let question = Question {
                text: "Proceed? [y/N] ",
                declined: "Cancelled.",
                unattended: Some("--yes"),
            };
            if let Err(code) = terminal.ask(question) {
                return code;
            }
        }
        terminal.listen();
        println!("Optimizing search-index storage…");
        let progress = Mutex::new(Progress::default());
        let show = |step: Option<RenewalStep<'_>>, is_complete| {
            let mut progress = progress
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match step {
                Some(step) => progress.show(step),
                None => progress.close(is_complete),
            }
        };
        let watch = |step: RenewalStep<'_>| {
            show(Some(step), false);
            if terminal.must_stop() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let result = store.renew_search_index_with(makes_smaller, Some(&watch));
        show(
            None,
            matches!(&result, Ok(renewal) if renewal.unfinished.is_none()),
        );
        let renewal = match result {
            Ok(renewal) => renewal,
            Err(error) => {
                println!(
                    "Error: optimization failed: {error}\nNo data was lost. Re-run to resume."
                );
                return 1;
            }
        };
        match renewal.unfinished {
            Some(Unfinished::Stopped) => {
                println!("Interrupted — no data was lost; re-run to resume.");
                return 130;
            }
            Some(unfinished) => {
                println!("Could not optimize: {}", unfinished.name());
                return 1;
            }
            None => {}
        }
        println!("✓ Search index optimized.");
        show_change(&store, &path, before, "  ");
        match renewal.file {
            FileSize::InUse => println!(
                "  (VACUUM skipped: another process is using the database. Re-run `ferrmes sessions optimize` with it \
                 closed to reclaim freed space.)"
            ),
            FileSize::Failed => println!(
                "  (VACUUM was skipped or failed — run `ferrmes sessions optimize` later to reclaim freed space.)"
            ),
            FileSize::Same | FileSize::Smaller => {}
        }
        0
    })
}

fn check_space(path: &Path, size: u64, makes_smaller: bool) -> Result<(), u8> {
    let space = path
        .parent()
        .and_then(|folder| rustix::fs::statvfs(folder).ok());
    let free = space.map(|space| space.f_bavail * space.f_frsize);
    let (text, is_enough) = space_text(path, size, free, makes_smaller);
    print!("{text}");
    if is_enough { Ok(()) } else { Err(1) }
}

/// What the person sees about the size, and if the work can go on. `free` is empty when nobody can say it.
///
/// The new index is there before the old one goes away, and the smaller file is a second copy.
#[expect(
    clippy::cast_precision_loss,
    reason = "the text shows one digit after the point"
)]
fn space_text(path: &Path, size: u64, free: Option<u64>, makes_smaller: bool) -> (String, bool) {
    let mut text = format!(
        "Search-index optimization for {}\n  Current database size: {:.1} MB\n",
        path.display(),
        size as f64 / MB
    );
    if let Some(free) = free {
        let free = free as f64;
        let (needed, with) = if makes_smaller {
            (size as f64, " incl. VACUUM")
        } else {
            ((size as f64 * 0.3).trunc(), "")
        };
        text = format!(
            "{text}  Free disk: {:.0} MB (need ~{:.0} MB to complete{with})\n",
            free / MB,
            needed / MB
        );
        if free < needed {
            text += "\n⚠ Not enough free disk to complete safely. Free up space, or run with --no-vacuum (rebuilds the \
                     index but doesn't reclaim space until a later VACUUM).\n";
            return (text, false);
        }
    }
    if size as f64 / MB > 500.0 {
        text += "  This may take a while on a large database. It runs in the foreground with progress below; safe to \
                 Ctrl-C and re-run (it resumes).\n";
    }
    (text, true)
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |file| file.len())
}

/// Another program can hold a part of the new file in the log, so the size comes from the pages.
#[expect(
    clippy::cast_precision_loss,
    reason = "the text shows one digit after the point"
)]
fn show_change(store: &Store, path: &Path, before: u64, start: &str) {
    let after = store.logical_size().unwrap_or_else(|| file_size(path)) as f64 / MB;
    let before = before as f64 / MB;
    let saved = before - after;
    let change = if saved >= 0.0 {
        format!("reclaimed {saved:.1} MB")
    } else {
        format!("grew by {:.1} MB", -saved)
    };
    println!("{start}Database size: {before:.1} MB -> {after:.1} MB ({change})");
}

/// One line for each part of the work. It writes over itself.
#[derive(Default)]
struct Progress {
    part: Option<(u8, String)>,
    /// The line of the part when all of it is done, if somebody can count it.
    last: Option<String>,
    line: String,
}

impl Progress {
    fn show(&mut self, step: RenewalStep<'_>) {
        let part = match step {
            RenewalStep::Messages { .. } => (0, String::new()),
            RenewalStep::OldTable { name, .. } => (1, name.to_owned()),
            RenewalStep::Smaller { .. } => (2, String::new()),
        };
        if self.part.as_ref() != Some(&part) {
            // The work is at the next part, so the one before it is complete.
            self.close(true);
            self.part = Some(part);
        }
        if matches!(step, RenewalStep::Messages { total: 0, .. }) {
            return;
        }
        self.last = complete(step).map(line_of);
        self.draw(line_of(step));
    }

    fn draw(&mut self, line: String) {
        if line == self.line {
            return;
        }
        let width = self.line.chars().count();
        let rest = width.saturating_sub(line.chars().count());
        print!("\r{line}{:rest$}", "");
        std::io::Write::flush(&mut std::io::stdout()).ok();
        self.line = line;
    }

    fn close(&mut self, is_complete: bool) {
        let last = self.last.take();
        if let Some(line) = last.filter(|_| is_complete) {
            self.draw(line);
        }
        if !self.line.is_empty() {
            println!();
        }
        self.line.clear();
    }
}

fn complete(step: RenewalStep<'_>) -> Option<RenewalStep<'_>> {
    match step {
        RenewalStep::Messages { total, is_slow, .. } => Some(RenewalStep::Messages {
            done: total,
            total,
            is_slow,
        }),
        RenewalStep::OldTable {
            name,
            number,
            count,
            total,
            is_slow,
            ..
        } => Some(RenewalStep::OldTable {
            name,
            number,
            count,
            done: total,
            total,
            is_slow,
        }),
        RenewalStep::Smaller { .. } => None,
    }
}

fn line_of(step: RenewalStep<'_>) -> String {
    let counts = |done: u64, total: u64, unit: &str, is_slow| {
        let percent = (done * 100)
            .checked_div(total)
            .map_or(100, |part| part.min(100));
        let slow = if is_slow {
            " — paced: another process is using the database"
        } else {
            ""
        };
        format!(
            "{percent:3}% ({}/{} {unit}){slow}",
            with_commas(done),
            with_commas(total)
        )
    };
    match step {
        RenewalStep::Messages {
            done,
            total,
            is_slow,
        } => format!(
            "  Rebuilding index: {}",
            counts(done, total, "messages", is_slow)
        ),
        RenewalStep::OldTable {
            name,
            number,
            count,
            done,
            total,
            is_slow,
        } => format!(
            "  Reclaiming old index: table {number}/{count} ({}) {}",
            name.strip_prefix("fts_v22_trash_").unwrap_or(name),
            counts(done, total, "rows", is_slow)
        ),
        RenewalStep::Smaller {
            elapsed,
            size,
            expected_size,
        } => {
            let seconds = elapsed.as_secs();
            format!(
                "  Compacting database (VACUUM): {}m {:02}s elapsed, {} MB → ~{} MB",
                seconds / 60,
                seconds % 60,
                megabytes(size),
                megabytes(expected_size)
            )
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the text shows one digit after the point"
)]
fn megabytes(bytes: u64) -> String {
    let text = format!("{:.1}", bytes as f64 / MB);
    let (whole, part) = text.split_once('.').unwrap_or((&text, "0"));
    let whole = whole.parse().map_or_else(|_| whole.to_owned(), with_commas);
    format!("{whole}.{part}")
}

#[cfg(test)]
mod tests {
    use ferrmes_storage::StoreOptions;
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Space {
        size: u64,
        free: Option<u64>,
        makes_smaller: bool,
        text: String,
        goes_on: bool,
    }

    /// The answers are from `test-kit/optimize_space_oracle.py`.
    #[test]
    fn the_free_disk_decides_as_in_hermes() {
        let answers = include_str!("../../../tests/sessions/optimize_space.json");
        let answers: Vec<Space> = serde_json::from_str(answers).unwrap();
        assert!(!answers.is_empty());
        let path = Path::new("/home/user/.hermes/state.db");
        for answer in answers {
            assert_eq!(
                space_text(path, answer.size, answer.free, answer.makes_smaller),
                (answer.text, answer.goes_on)
            );
        }
    }

    /// `_cmd_optimize_storage` of Hermes ends with `no such table: state_meta` here.
    #[test]
    fn a_file_that_does_not_answer_is_no_success() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        let store = Store::open(&path, StoreOptions::default()).unwrap();
        assert_eq!(end_without_work(&store), Some(0));
        let other = rusqlite::Connection::open(&path).unwrap();
        other.execute_batch("DROP TABLE state_meta").unwrap();
        assert_eq!(end_without_work(&store), Some(1));
    }
}
