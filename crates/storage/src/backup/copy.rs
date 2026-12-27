//! SQLite's online backup API. Behavior and diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    fs, io,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rusqlite::{
    Connection,
    backup::{Backup, StepResult},
};

use crate::{
    StoreError,
    error::is_lock,
    files::{
        FileId,
        header::read_open_file,
        live::{LiveConnection, read_start, try_with_closed_file},
    },
    store::test_run,
};

pub(super) const BACKUP_LOG: &str = "hermes_cli.backup_sqlite";
const STEP_PAGES: i32 = 256;
const BUSY_PAUSE: Duration = Duration::from_millis(10);
const WAL_BUSY_PAUSE: Duration = Duration::from_millis(100);
const MAX_RESTARTS: usize = 20;
const TARGET_STEP_SECONDS: f64 = 0.1;
const MAX_HOLD_SECONDS: f64 = 0.25;

pub(super) fn safe_copy(src: &Path, dst: &Path, wait: Duration) -> bool {
    match copy(src, dst, wait, || {}) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(target: BACKUP_LOG, "SQLite safe copy failed for {}: {error}", crate::hermes_format::show_path(src));
            false
        }
    }
}

fn copy(
    src: &Path,
    dst: &Path,
    wait: Duration,
    between_rollback_steps: impl FnMut(),
) -> Result<(), StoreError> {
    test_run::check(src)?;
    test_run::check(dst)?;
    let file_error = |source| StoreError::File {
        path: dst.to_owned(),
        source,
    };
    if FileId::of(dst).is_some_and(|id| FileId::of(src) == Some(id)) {
        return Err(file_error(io::Error::other(
            "snapshot destination is the source",
        )));
    }
    let secure = try_with_closed_file(dst, || {
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
            .open(dst)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))
    });
    match secure {
        Some(Ok(())) => (),
        Some(Err(error)) => {
            fs::remove_file(dst).ok();
            return Err(file_error(error));
        }
        None => return Err(file_error(io::Error::other("snapshot destination is open"))),
    }
    let result = copy_pages(src, dst, wait, between_rollback_steps);
    if result.is_err() {
        fs::remove_file(dst).ok();
    }
    result
}

fn copy_pages(
    src: &Path,
    dst: &Path,
    wait: Duration,
    between_rollback_steps: impl FnMut(),
) -> Result<(), StoreError> {
    let wal = read_start(src, 19)
        .or_else(|| {
            src.is_file()
                .then(|| read_open_file(src, 0, 19).ok())
                .flatten()
        })
        .is_some_and(|head| head.get(18) == Some(&2));
    let source = LiveConnection::read_only(src)?;
    source.busy_timeout(Duration::ZERO)?;
    let mut output = LiveConnection::open(dst)?;
    let mut busy = Busy::new(wait);
    if wal {
        // A write by another connection restarts a stepped snapshot, but WAL readers do not block commits.
        whole(&source, &mut output, &mut busy, WAL_BUSY_PAUSE)
    } else {
        rollback(&source, &mut output, &mut busy, between_rollback_steps)
    }
}

struct Busy {
    wait: Duration,
    last_progress: Instant,
}

impl Busy {
    fn new(wait: Duration) -> Self {
        Self {
            wait,
            last_progress: Instant::now(),
        }
    }

    fn pause(&self, pause: Duration) -> Result<(), StoreError> {
        if self.last_progress.elapsed() >= self.wait {
            return Err(StoreError::Backup(format!(
                "database remained locked for {} seconds",
                self.wait.as_secs_f64()
            )));
        }
        thread::sleep(pause);
        Ok(())
    }

    fn step(
        &mut self,
        backup: &Backup<'_, '_>,
        pages: i32,
    ) -> Result<(bool, Duration), StoreError> {
        loop {
            let started = Instant::now();
            match backup.step(pages)? {
                StepResult::Done => return Ok((true, started.elapsed())),
                StepResult::More => {
                    self.last_progress = Instant::now();
                    return Ok((false, started.elapsed()));
                }
                StepResult::Busy | StepResult::Locked => self.pause(BUSY_PAUSE)?,
                _ => {
                    return Err(StoreError::Backup("unexpected SQLite backup status".into()));
                }
            }
        }
    }
}

fn whole(
    src: &Connection,
    dst: &mut Connection,
    busy: &mut Busy,
    pause: Duration,
) -> Result<(), StoreError> {
    loop {
        let backup = Backup::new(src, dst)?;
        loop {
            match backup.step(-1) {
                Ok(StepResult::Done) => return Ok(()),
                Ok(StepResult::Busy | StepResult::Locked) => busy.pause(pause)?,
                Err(error) if is_lock(&error) => {
                    // An extended BUSY result may end the current handle, unlike plain BUSY or LOCKED.
                    busy.pause(pause)?;
                    break;
                }
                Err(error) => return Err(error.into()),
                Ok(_) => {
                    return Err(StoreError::Backup("unexpected SQLite backup status".into()));
                }
            }
        }
    }
}

#[derive(Default)]
struct Rate {
    pages: f64,
    seconds: f64,
    total: i32,
}

impl Rate {
    fn pages_per_second(&self) -> f64 {
        self.pages / self.seconds.max(1e-6)
    }
}

fn rollback(
    src: &Connection,
    dst: &mut Connection,
    busy: &mut Busy,
    mut between_steps: impl FnMut(),
) -> Result<(), StoreError> {
    let mut rate = Rate::default();
    let mut pages = STEP_PAGES;
    for _ in 0..=MAX_RESTARTS {
        let backup = Backup::new(src, dst)?;
        let mut previous = None;
        loop {
            let (done, elapsed) = busy.step(&backup, pages)?;
            let progress = backup.progress();
            let last = previous.unwrap_or(progress.pagecount);
            let restarted = previous.is_some() && progress.remaining >= last;
            rate.pages +=
                f64::from(if restarted { progress.pagecount } else { last } - progress.remaining);
            rate.total = progress.pagecount;
            rate.seconds += elapsed.as_secs_f64();
            if !done {
                between_steps();
            }
            if restarted {
                break;
            }
            if done {
                return Ok(());
            }
            previous = Some(progress.remaining);
        }
        // Rate has units of pages/s; the time budget bounds how long each step holds up a writer.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "whole pages; a rate above i32::MAX saturates"
        )]
        {
            pages = STEP_PAGES.max((rate.pages_per_second() * TARGET_STEP_SECONDS) as i32);
        }
    }
    let expected_hold = f64::from(rate.total) / rate.pages_per_second().max(1.0);
    if expected_hold > MAX_HOLD_SECONDS {
        return Err(StoreError::Backup(format!(
            "state.db uses a rollback journal and is written continuously; a consistent snapshot would block those writes for about {expected_hold:.1}s, so it was not taken. Retry when no agent turn is running."
        )));
    }
    whole(src, dst, busy, BUSY_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BACK-001: an actual rollback-journal writer commits between copy steps, as in Hermes' backup test.
    #[test]
    fn a_rollback_writer_commits_between_backup_steps() {
        let home = tempfile::tempdir().unwrap();
        let src = home.path().join("state.db");
        let dst = home.path().join("archive.db");
        let writer = Connection::open(&src).unwrap();
        writer
            .execute_batch(
                "PRAGMA journal_mode=DELETE;
            CREATE TABLE messages (body TEXT);
            WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<1000)
            INSERT INTO messages SELECT hex(zeroblob(2048)) FROM seq;",
            )
            .unwrap();
        writer.busy_timeout(Duration::ZERO).unwrap();
        let mut commits = 0;
        let result = copy(&src, &dst, Duration::from_secs(1), || {
            commits += 1;
            assert!(
                commits <= 2 * (MAX_RESTARTS + 1),
                "the copy did not bound its restarts"
            );
            writer
                .execute("INSERT INTO messages VALUES ('live turn')", [])
                .unwrap();
        });
        assert!(
            commits >= 2,
            "the writer did not get in on successive steps"
        );
        let outcome = match result {
            Ok(()) => {
                let destination = Connection::open(&dst).unwrap();
                let integrity: String = destination
                    .query_row("PRAGMA integrity_check", [], |row| row.get(0))
                    .unwrap();
                serde_json::json!([true, dst.exists(), integrity])
            }
            Err(error) => {
                assert!(
                    error.to_string().contains("written continuously"),
                    "{error}"
                );
                serde_json::json!([false, dst.exists(), null])
            }
        };
        let answers: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/hermes/backup_answers.json")).unwrap();
        assert!(
            answers["rollback_between_steps"]
                .as_array()
                .unwrap()
                .contains(&outcome),
            "{outcome}"
        );
    }
}
