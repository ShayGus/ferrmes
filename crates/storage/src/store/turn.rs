//! Who may use the connection that writes. A thread that waits too long names the one that has it.
//!
//! The log line is from Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    fmt::{self, Display},
    panic::Location,
    path::{Path, PathBuf},
    sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use tracing::warn;

use crate::hermes_format::{LOG, repr::str_repr};

/// If a write stops for a long time, all that wait for it give up at the same moment.
const BETWEEN_LINES: Duration = Duration::from_secs(30);

static LAST_LINES: LazyLock<Mutex<HashMap<PathBuf, Instant>>> = LazyLock::new(Mutex::default);

/// A place in the code. The log gets no statement and no value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site(&'static Location<'static>);

impl Site {
    #[track_caller]
    pub(crate) fn here() -> Self {
        Self(Location::caller())
    }
}

impl Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = Path::new(self.0.file()).with_extension("");
        let file = if file.ends_with("mod") {
            super::super::files::folder_of(&file)
        } else {
            &file
        };
        let name = file.file_name().unwrap_or_default();
        write!(f, "{}:{}", name.display(), self.0.line())
    }
}

#[derive(Debug)]
enum Seat {
    Free,
    /// Hermes does not name a checkpoint or a repair either.
    Taken,
    TakenBy {
        thread: String,
        site: Site,
        since: Instant,
    },
}

#[derive(Debug)]
pub(super) struct Turns {
    path: PathBuf,
    seat: Mutex<Seat>,
    is_free: Condvar,
}

/// The turn ends with its drop.
#[derive(Debug)]
pub(super) struct Turn<'a>(&'a Turns);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.seat() = Seat::Free;
        self.0.is_free.notify_one();
    }
}

fn this_thread() -> String {
    thread::current().name().unwrap_or("?").to_owned()
}

impl Turns {
    pub(super) fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            seat: Mutex::new(Seat::Free),
            is_free: Condvar::new(),
        }
    }

    fn seat(&self) -> MutexGuard<'_, Seat> {
        self.seat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until the seat is free. `site` is `None` for work that the log does not name.
    pub(super) fn wait(&self, site: Option<Site>) -> Turn<'_> {
        let seat = self
            .is_free
            .wait_while(self.seat(), |seat| !matches!(seat, Seat::Free));
        self.take(seat.unwrap_or_else(PoisonError::into_inner), site)
    }

    /// The same, but not for longer than `wait`.
    pub(super) fn wait_for(&self, wait: Duration, site: Option<Site>) -> Option<Turn<'_>> {
        let (seat, waited) = self
            .is_free
            .wait_timeout_while(self.seat(), wait, |seat| !matches!(seat, Seat::Free))
            .unwrap_or_else(PoisonError::into_inner);
        (!waited.timed_out()).then(|| self.take(seat, site))
    }

    fn take(&self, mut seat: MutexGuard<'_, Seat>, site: Option<Site>) -> Turn<'_> {
        *seat = site.map_or(Seat::Taken, |site| Seat::TakenBy {
            thread: this_thread(),
            site,
            since: Instant::now(),
        });
        drop(seat);
        Turn(self)
    }

    /// Writes who has the turn, for a write that gave up.
    pub(super) fn log_owner(&self, waiter: Site) {
        let mut last = LAST_LINES.lock().unwrap_or_else(PoisonError::into_inner);
        if !is_due(&mut last, &self.path, Instant::now()) {
            return;
        }
        drop(last);
        let owner = match &*self.seat() {
            Seat::TakenBy {
                thread,
                site,
                since,
            } => format!(
                "thread {} in {site} (held for {:.1}s)",
                str_repr(thread.as_str()),
                since.elapsed().as_secs_f64()
            ),
            Seat::Taken | Seat::Free => {
                "an untracked holder (a read served on the writer connection, a checkpoint or maintenance)"
                    .to_owned()
            }
        };
        warn!(
            target: LOG,
            "{}: in-process writer mutex unavailable within write patience for {waiter} on thread {}; held by {owner}. \
             Not a foreign SQLite writer; the refused write is retried or deferred by its caller. Logged at most once per \
             {}s per database.",
            self.path.file_name().unwrap_or_default().display(),
            str_repr(this_thread().as_str()),
            BETWEEN_LINES.as_secs(),
        );
    }
}

fn is_due(last: &mut HashMap<PathBuf, Instant>, path: &Path, now: Instant) -> bool {
    let is_early = last
        .get(path)
        .is_some_and(|last| now.duration_since(*last) < BETWEEN_LINES);
    if !is_early {
        last.insert(path.to_owned(), now);
    }
    !is_early
}
