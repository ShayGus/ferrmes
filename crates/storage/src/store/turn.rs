//! Who may use the connection that writes. A thread that waits too long names the one that has it.
//!
//! The log line is from Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    any::type_name,
    collections::HashMap,
    fmt::{self, Display},
    panic::Location,
    path::{Path, PathBuf},
    sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use tracing::warn;

use crate::hermes_format::{LOG, repr::str_repr, show_path};

/// If a write stops for a long time, all that wait for it give up at the same moment.
const BETWEEN_LINES: Duration = Duration::from_secs(30);

static LAST_LINES: LazyLock<Mutex<HashMap<PathBuf, Instant>>> = LazyLock::new(Mutex::default);

/// The function that has some work for the file. The log gets no statement and no value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site(&'static str);

impl Site {
    /// The type of a closure has the name of the function that it is in.
    pub(crate) fn of<W>(_work: &W) -> Self {
        Self(type_name::<W>())
    }
}

/// `MODULE:FUNCTION`, or `MODULE:TYPE.FUNCTION`.
impl Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = parts_of(self.0);
        while parts.last() == Some(&"{{closure}}") {
            parts.pop();
        }
        let function = parts.pop().and_then(|name| name.split('<').next());
        let function = function.unwrap_or("?");
        let part = parts.pop().unwrap_or("?");
        if let Some(of_type) = part.strip_prefix("<impl ") {
            let of_type = of_type.rsplit([':', ' ']).next().unwrap_or(of_type);
            let module = parts.pop().unwrap_or("?");
            return write!(f, "{module}:{}.{function}", of_type.trim_end_matches('>'));
        }
        if part.starts_with(char::is_uppercase) {
            let module = parts.pop().unwrap_or("?");
            return write!(f, "{module}:{part}.{function}");
        }
        write!(f, "{part}:{function}")
    }
}

/// The parts of a path, where `<impl a::B>` is one part.
fn parts_of(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    for (place, sign) in path.char_indices() {
        match sign {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                if start < place {
                    parts.push(&path[start..place]);
                }
                start = place + 1;
            }
            _ => {}
        }
    }
    parts.push(&path[start..]);
    parts
}

/// Who opened a store: `MODULE.FUNCTION:LINE`. Rust knows the name of the function only if the caller says it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Creator {
    function: Option<&'static str>,
    place: &'static Location<'static>,
}

impl Creator {
    #[track_caller]
    pub(crate) fn here(function: Option<&'static str>) -> Self {
        Self {
            function,
            place: Location::caller(),
        }
    }
}

impl Display for Creator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = Path::new(self.place.file()).with_extension("");
        let file = if file.ends_with("mod") {
            super::super::files::folder_of(&file)
        } else {
            &file
        };
        let module = file.file_name().unwrap_or_default().display();
        let function = self.function.unwrap_or("?");
        write!(f, "{module}.{function}:{}", self.place.line())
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
            show_path(self.path.file_name().unwrap_or_default()),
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Part;

    impl Part {
        fn work() -> Site {
            Site::of(&|| ())
        }
    }

    impl From<Part> for Site {
        fn from(_: Part) -> Self {
            Self::of(&|| || ())
        }
    }

    fn work<T>(_: T) -> Site {
        Site::of(&|| ())
    }

    /// `describe_site` in `_state/write.py` of Hermes: the module and the function, so a person finds the slow work.
    #[test]
    fn a_site_is_the_function_that_has_the_work() {
        assert_eq!(work(0).to_string(), "tests:work");
        assert_eq!(Part::work().to_string(), "tests:Part.work");
        assert_eq!(
            Site::of(&|| ()).to_string(),
            "tests:a_site_is_the_function_that_has_the_work"
        );
        let of_store =
            "ferrmes_storage::sessions::<impl ferrmes_storage::store::Store>::session::{{closure}}";
        assert_eq!(Site(of_store).to_string(), "sessions:Store.session");
    }
}
