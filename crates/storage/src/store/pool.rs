//! The connections that only read. A read with one of them does not wait for a write.
//!
//! Each one costs open files of the system, and a program that has no more of them stops to work in places far from here.
//! So there are limits: for a file, for the program, and for all open files of the program. At a limit, a read waits for
//! a moment, and then it uses the connection that writes. The rules and the log lines are those of
//! `_state/readpool.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    fs, io, mem,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use rusqlite::Connection;
use rustix::{
    io::Errno,
    process::{Resource, getrlimit},
};
use tracing::{debug, info, warn};

use crate::{
    DatabaseSettings,
    error::sqlite_message,
    files::{live::LiveConnection, resolved},
    hermes_format::{LOG, show_path},
    journal::apply_settings,
};

use super::{open::LABEL, turn::Creator};

/// How long a read waits for the commit of another program.
pub(super) const WAIT_TO_READ: Duration = Duration::from_secs(5);
const MOST_IN_FILE: usize = 8;
/// A search can take long. So other reads always find a reader.
const MOST_SEARCHES: usize = MOST_IN_FILE / 2;
/// A gateway has one file for each profile, so a limit for each file is not enough.
const MOST_IN_PROGRAM: usize = 24;
/// Short, because all the connections can hang on a slow disk. Long enough for the end of a usual read.
const WAIT_FOR_CONNECTION: Duration = Duration::from_millis(500);
const PAUSE_AFTER_FAILURE: Duration = Duration::from_mins(1);
const MOST_LONG_READS: usize = 4;
/// A long read opens the database and its log.
const FILES_OF_LONG_READ: usize = 2;
/// Open files for all the other work of the program.
const RESERVE: usize = 64;
/// The count of the open files is good for so long.
const COUNT_IS_GOOD_FOR: Duration = Duration::from_millis(250);
const BETWEEN_LINES: Duration = Duration::from_mins(1);
/// With more stores than this on one file, the log gets a warning.
const USUAL_STORES: usize = 4;

static IN_PROGRAM: Permits = Permits(AtomicUsize::new(MOST_IN_PROGRAM));
static RETURNS: Returns = Returns {
    count: Mutex::new(0),
    changed: Condvar::new(),
};
/// The entry of a file ends with its last store.
static BUDGETS: LazyLock<Mutex<HashMap<PathBuf, Weak<Budget>>>> = LazyLock::new(Mutex::default);
static OPEN_FILES: Mutex<Option<(Instant, OpenFiles)>> = Mutex::new(None);
/// How many long reads open their files now, in all files. One thread at a time counts and adds.
static LONG_READS_THAT_OPEN: Mutex<usize> = Mutex::new(0);
static SATURATED: LazyLock<Mutex<HashMap<PathBuf, Saturation>>> = LazyLock::new(Mutex::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many more are allowed.
#[derive(Debug)]
struct Permits(AtomicUsize);

impl Permits {
    fn take(&self) -> bool {
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(1)
            })
            .is_ok()
    }

    fn give_back(&self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}

/// Counts what makes a new try of a waiting read useful. A read notes the count before it looks, so it misses nothing.
struct Returns {
    count: Mutex<u64>,
    changed: Condvar,
}

impl Returns {
    fn count(&self) -> u64 {
        *lock(&self.count)
    }

    fn add(&self) {
        *lock(&self.count) += 1;
        self.changed.notify_all();
    }

    /// Whether the count changed since `seen`, after a wait of at most this time.
    fn changed_since(&self, seen: u64, wait: Duration) -> bool {
        let waited = self
            .changed
            .wait_timeout_while(lock(&self.count), wait, |count| *count == seen);
        let (count, _) = waited.unwrap_or_else(PoisonError::into_inner);
        *count != seen
    }
}

/// A connection that counts for the limits until it is closed.
#[derive(Debug)]
pub(super) struct PooledConnection {
    // The order counts: the permits go back after the close, and those who wait hear it last.
    conn: LiveConnection,
    _permit: Permit,
}

#[derive(Debug)]
struct Permit(Arc<Budget>);

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.in_file.give_back();
        IN_PROGRAM.give_back();
        RETURNS.add();
    }
}

/// The readers of one store.
#[derive(Debug)]
pub(super) struct Pool {
    path: PathBuf,
    settings: DatabaseSettings,
    budget: Arc<Budget>,
    state: Mutex<PoolState>,
    /// The file has a write-ahead log. Without one, a reader would stop the commits.
    is_in_use: AtomicBool,
}

#[derive(Debug, Default)]
struct PoolState {
    idle: Vec<PooledConnection>,
    /// The readers do not come back after a close, also when the store opens again.
    is_closed: bool,
    failed_at: Option<Instant>,
}

impl PoolState {
    /// Whether a new connection makes no sense now.
    fn is_out_of_use(&self) -> bool {
        self.is_closed
            || self
                .failed_at
                .is_some_and(|failed_at| failed_at.elapsed() < PAUSE_AFTER_FAILURE)
    }
}

impl Pool {
    pub(super) fn new(path: &Path, settings: DatabaseSettings, uses_log: bool) -> Arc<Self> {
        Arc::new(Self {
            path: path.to_owned(),
            settings,
            budget: Budget::of(path),
            state: Mutex::default(),
            is_in_use: AtomicBool::new(uses_log),
        })
    }

    pub(super) fn budget(&self) -> &Budget {
        &self.budget
    }

    pub(super) fn is_in_use(&self) -> bool {
        self.is_in_use.load(Ordering::Acquire)
    }

    pub(super) fn set_in_use(&self, uses_log: bool) {
        self.is_in_use.store(uses_log, Ordering::Release);
    }

    /// Does work with a reader. `None` if there is none, and then the work did not start.
    pub(super) fn with_reader<T>(&self, work: impl FnOnce(&Connection) -> T) -> Option<T> {
        let reader = self.take()?;
        let loan = self.budget.note_loan();
        let result = work(&reader.conn);
        drop(loan);
        self.give_back(reader);
        Some(result)
    }

    fn give_back(&self, reader: PooledConnection) {
        let mut state = lock(&self.state);
        if state.is_closed {
            drop(state);
            drop(reader);
            return;
        }
        state.idle.push(reader);
        drop(state);
        RETURNS.add();
    }

    fn take(&self) -> Option<PooledConnection> {
        if !self.is_in_use() {
            return None;
        }
        let seen = RETURNS.count();
        if let Some(reader) = self.take_idle().or_else(|| self.open()) {
            return Some(reader);
        }
        if lock(&self.state).is_out_of_use() {
            return None;
        }
        if has_room_for(1, false) {
            let start = Instant::now();
            let waited = self.wait(seen, start);
            let is_served = matches!(waited, Waited::Served(_));
            self.budget.note_wait(start.elapsed(), is_served);
            match waited {
                Waited::Served(reader) => return Some(reader),
                Waited::OutOfUse => return None,
                Waited::TooLong => {}
            }
        }
        let line = lock(&SATURATED)
            .entry(self.path.clone())
            .or_default()
            .line(&self.path, Instant::now());
        if let Some(line) = line {
            warn!(target: LOG, "{line}");
        }
        None
    }

    fn wait(&self, mut seen: u64, start: Instant) -> Waited {
        loop {
            let left = WAIT_FOR_CONNECTION.saturating_sub(start.elapsed());
            let has_changed = RETURNS.changed_since(seen, left);
            if lock(&self.state).is_closed {
                return Waited::OutOfUse;
            }
            seen = RETURNS.count();
            if let Some(reader) = self.take_idle().or_else(|| self.open()) {
                return Waited::Served(reader);
            }
            if lock(&self.state).is_out_of_use() || !has_room_for(1, false) {
                return Waited::OutOfUse;
            }
            if !has_changed || start.elapsed() >= WAIT_FOR_CONNECTION {
                return Waited::TooLong;
            }
        }
    }

    fn take_idle(&self) -> Option<PooledConnection> {
        lock(&self.state).idle.pop()
    }

    fn open(&self) -> Option<PooledConnection> {
        if !self.is_in_use() || lock(&self.state).is_out_of_use() {
            return None;
        }
        // Before the open: who opens first and asks later can have too many for a moment.
        let permit = self.budget.permit(self)?;
        match self.connect() {
            Ok(conn) => Some(PooledConnection {
                conn,
                _permit: permit,
            }),
            Err(error) => {
                lock(&self.state).failed_at = Some(Instant::now());
                debug!(
                    target: LOG,
                    "read-only connection open failed for {}\n{}",
                    show_path(&self.path),
                    sqlite_message(&error),
                );
                None
            }
        }
    }

    fn connect(&self) -> rusqlite::Result<LiveConnection> {
        let conn = LiveConnection::read_only(&self.path)?;
        conn.busy_timeout(WAIT_TO_READ)?;
        apply_settings(&conn, LABEL, &self.settings.now())?;
        Ok(conn)
    }

    /// A reader that works at this moment closes itself when its work ends.
    pub(super) fn close(&self) {
        let mut state = lock(&self.state);
        state.is_closed = true;
        let idle = mem::take(&mut state.idle);
        drop(state);
        RETURNS.add();
        drop(idle);
    }

    /// Says that a store with a connection of its own that writes uses this pool.
    pub(super) fn join(self: &Arc<Self>, creator: Creator) {
        let mut members = lock(&self.budget.members);
        members.list.push((Arc::downgrade(self), creator));
        members.list.retain(|(member, _)| member.strong_count() > 0);
        let count = members.list.len();
        if count <= USUAL_STORES || mem::replace(&mut members.has_warned, true) {
            return;
        }
        let mut sites: Vec<_> = members
            .list
            .iter()
            .map(|(_, creator)| creator.to_string())
            .collect();
        drop(members);
        sites.sort();
        warn!(
            target: LOG,
            "{count} live SessionDB handles on {} in this process; each holds its own writer connection (read \
             connections are capped at {MOST_IN_FILE} for the file). A long-lived process should share one handle per \
             path. Created at: {}",
            show_path(&self.path),
            sites.join(", "),
        );
    }

    pub(super) fn leave(&self) {
        lock(&self.budget.members)
            .list
            .retain(|(member, _)| !std::ptr::eq(member.as_ptr(), self));
    }
}

enum Waited {
    Served(PooledConnection),
    /// The store closed, or no more files can open.
    OutOfUse,
    TooLong,
}

/// What all stores of one file share.
#[derive(Debug)]
pub(super) struct Budget {
    /// Without links.
    path: PathBuf,
    in_file: Permits,
    members: Mutex<Members>,
    numbers: Mutex<Numbers>,
    long_reads: AtomicUsize,
    /// How many more searches can start.
    searches: Mutex<usize>,
    search_ended: Condvar,
}

#[derive(Debug, Default)]
struct Members {
    list: Vec<(Weak<Pool>, Creator)>,
    has_warned: bool,
}

/// They start again when the last store of the file goes away.
#[derive(Debug)]
struct Numbers {
    in_use: usize,
    reads: u64,
    most_in_use: usize,
    waits: u64,
    waited: Duration,
    longest_wait: Duration,
    waits_without_reader: u64,
    reads_of_writer: u64,
    last_line: Instant,
}

/// A reader at work.
struct Loan<'a>(&'a Budget);

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        lock(&self.0.numbers).in_use -= 1;
    }
}

impl Budget {
    pub(super) fn of(path: &Path) -> Arc<Self> {
        let path = resolved(path);
        let mut budgets = lock(&BUDGETS);
        if let Some(budget) = budgets.get(&path).and_then(Weak::upgrade) {
            return budget;
        }
        budgets.retain(|_, budget| budget.strong_count() > 0);
        let budget = Arc::new(Self {
            path: path.clone(),
            in_file: Permits(AtomicUsize::new(MOST_IN_FILE)),
            members: Mutex::default(),
            numbers: Mutex::new(Numbers::new(Instant::now())),
            long_reads: AtomicUsize::new(0),
            searches: Mutex::new(MOST_SEARCHES),
            search_ended: Condvar::new(),
        });
        budgets.insert(path, Arc::downgrade(&budget));
        budget
    }

    fn permit(self: &Arc<Self>, asker: &Pool) -> Option<Permit> {
        if !has_room_for(1, false) {
            return None;
        }
        let in_file = || self.in_file.take();
        let has_place = in_file() || (self.close_idle(Some(asker)) && in_file());
        if !has_place {
            return None;
        }
        // Another thread can be faster than this one after a close. That is no reason to close more.
        let has_place = IN_PROGRAM.take() || (close_idle_anywhere() && IN_PROGRAM.take());
        if !has_place {
            self.in_file.give_back();
            return None;
        }
        Some(Permit(Arc::clone(self)))
    }

    /// Closes one reader that nobody uses now, but none of `asker`: that one looked already.
    fn close_idle(&self, asker: Option<&Pool>) -> bool {
        let members: Vec<_> = lock(&self.members)
            .list
            .iter()
            .filter_map(|(member, _)| member.upgrade())
            .collect();
        members
            .iter()
            .filter(|member| asker.is_none_or(|asker| !std::ptr::eq(asker, &raw const ***member)))
            .any(|member| member.take_idle().is_some())
    }

    fn note_loan(&self) -> Loan<'_> {
        let mut numbers = lock(&self.numbers);
        numbers.in_use += 1;
        numbers.reads += 1;
        numbers.most_in_use = numbers.most_in_use.max(numbers.in_use);
        self.log_numbers(numbers);
        Loan(self)
    }

    fn note_wait(&self, waited: Duration, is_served: bool) {
        let mut numbers = lock(&self.numbers);
        numbers.waits += 1;
        numbers.waited += waited;
        numbers.longest_wait = numbers.longest_wait.max(waited);
        numbers.waits_without_reader += u64::from(!is_served);
    }

    /// A read used the connection that writes, and all writes waited for it.
    pub(super) fn note_read_of_writer(&self) {
        let mut numbers = lock(&self.numbers);
        numbers.reads_of_writer += 1;
        self.log_numbers(numbers);
    }

    fn log_numbers(&self, mut numbers: MutexGuard<'_, Numbers>) {
        let line = numbers.line(&self.path, Instant::now());
        drop(numbers);
        if let Some(line) = line {
            info!(target: LOG, "{line}");
        }
    }

    /// Waits until fewer than [`MOST_SEARCHES`] others search in the file.
    pub(super) fn search_permit(&self) -> SearchPermit<'_> {
        let waited = self
            .search_ended
            .wait_while(lock(&self.searches), |left| *left == 0);
        *waited.unwrap_or_else(PoisonError::into_inner) -= 1;
        SearchPermit(self)
    }

    /// Takes a place for a reader with a connection of its own for one long read. `None` if there are too many, or if the
    /// program has too many open files.
    pub(super) fn long_read(self: &Arc<Self>) -> Option<LongRead> {
        let mut opening = lock(&LONG_READS_THAT_OPEN);
        if self.long_reads.load(Ordering::Acquire) >= MOST_LONG_READS {
            return None;
        }
        // The count does not have the files of those that open now.
        let needed = FILES_OF_LONG_READ * (1 + *opening);
        let has_room =
            has_room_for(needed, true) || (close_idle_anywhere() && has_room_for(needed, true));
        if !has_room {
            return None;
        }
        self.long_reads.fetch_add(1, Ordering::AcqRel);
        *opening += 1;
        Some(LongRead {
            budget: Arc::clone(self),
            is_opening: true,
        })
    }
}

/// The place of one search. Its drop gives it to the next one.
#[derive(Debug)]
pub(crate) struct SearchPermit<'a>(&'a Budget);

impl Drop for SearchPermit<'_> {
    fn drop(&mut self) {
        *lock(&self.0.searches) += 1;
        self.0.search_ended.notify_one();
    }
}

/// The place of one long read.
#[derive(Debug)]
pub(super) struct LongRead {
    budget: Arc<Budget>,
    is_opening: bool,
}

impl LongRead {
    /// From now on, the count of the open files has its files.
    pub(super) fn note_opened(&mut self) {
        if mem::take(&mut self.is_opening) {
            *lock(&LONG_READS_THAT_OPEN) -= 1;
        }
    }
}

impl Drop for LongRead {
    fn drop(&mut self) {
        self.budget.long_reads.fetch_sub(1, Ordering::AcqRel);
        self.note_opened();
    }
}

impl Numbers {
    fn new(now: Instant) -> Self {
        Self {
            in_use: 0,
            reads: 0,
            most_in_use: 0,
            waits: 0,
            waited: Duration::ZERO,
            longest_wait: Duration::ZERO,
            waits_without_reader: 0,
            reads_of_writer: 0,
            last_line: now,
        }
    }

    fn line(&mut self, path: &Path, now: Instant) -> Option<String> {
        if now.duration_since(self.last_line) < BETWEEN_LINES {
            return None;
        }
        self.last_line = now;
        Some(format!(
            "read pool stats for {}: reads={} peak_in_use={}/{MOST_IN_FILE} waits={} wait_total={:.3}s wait_max={:.3}s \
             waits_unserved={} writer_reads={}",
            show_path(path),
            self.reads,
            self.most_in_use,
            self.waits,
            self.waited.as_secs_f64(),
            self.longest_wait.as_secs_f64(),
            self.waits_without_reader,
            self.reads_of_writer,
        ))
    }
}

/// The reads that got no reader, since the last line about them.
#[derive(Debug, Default)]
struct Saturation {
    last_line: Option<Instant>,
    since_then: u64,
}

impl Saturation {
    fn line(&mut self, path: &Path, now: Instant) -> Option<String> {
        let is_early = |last| now.duration_since(last) < BETWEEN_LINES;
        if self.last_line.is_some_and(is_early) {
            self.since_then += 1;
            return None;
        }
        let since_then = mem::take(&mut self.since_then);
        let more = self
            .last_line
            .replace(now)
            .map(|_| format!(" ({since_then} more reads since the last warning)"));
        Some(format!(
            "read pool at capacity ({MOST_IN_FILE}) for {}; serving this read from the locked writer connection, so it \
             waits behind every in-flight write{}. Sustained, this means long writes or slow storage (a network \
             filesystem) are holding readers too. Logged at most once per {}s per database.",
            show_path(path),
            more.unwrap_or_default(),
            BETWEEN_LINES.as_secs(),
        ))
    }
}

/// A profile that is quiet must not keep what a busy one needs.
fn close_idle_anywhere() -> bool {
    let budgets: Vec<_> = lock(&BUDGETS).values().filter_map(Weak::upgrade).collect();
    budgets.iter().any(|budget| budget.close_idle(None))
}

#[derive(Clone, Copy, Debug)]
enum OpenFiles {
    Count(usize),
    /// Not even the count could open a file.
    Full,
    Unknown,
}

impl OpenFiles {
    fn count() -> Self {
        for folder in ["/proc/self/fd", "/dev/fd"] {
            match fs::read_dir(folder) {
                // The one that lists the folder is open too, as in Python.
                Ok(files) => return Self::Count(files.count()),
                Err(error) if is_out_of_files(&error) => return Self::Full,
                Err(_) => {}
            }
        }
        Self::Unknown
    }

    /// Without a limit or a count, nothing speaks against one more file.
    fn has_room_for(self, needed: usize, limit: Option<usize>) -> bool {
        match (self, limit) {
            (Self::Unknown, _) | (_, None) => true,
            (Self::Full, Some(_)) => false,
            (Self::Count(count), Some(limit)) => count + needed + RESERVE <= limit,
        }
    }
}

fn is_out_of_files(error: &io::Error) -> bool {
    [Errno::MFILE, Errno::NFILE]
        .iter()
        .any(|errno| error.raw_os_error() == Some(errno.raw_os_error()))
}

fn has_room_for(needed: usize, is_new_count: bool) -> bool {
    let limit = getrlimit(Resource::Nofile).current;
    let Some(limit) = limit.and_then(|limit| usize::try_from(limit).ok()) else {
        return true;
    };
    let now = Instant::now();
    let known = *lock(&OPEN_FILES);
    let known = known.filter(|(at, files)| {
        !is_new_count
            && !matches!(files, OpenFiles::Unknown)
            && now.duration_since(*at) < COUNT_IS_GOOD_FOR
    });
    let files = known.map_or_else(
        || {
            let files = OpenFiles::count();
            *lock(&OPEN_FILES) = Some((now, files));
            files
        },
        |(_, files)| files,
    );
    files.has_room_for(needed, Some(limit))
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        os::unix::ffi::OsStrExt,
        sync::{Barrier, mpsc},
        thread::{self, Scope},
    };

    use ferrmes_types::{NewSession, SessionId, Source};

    use super::*;
    use crate::{
        Notices, ReadOptions, Reader, SqliteProblem, Store, StoreError, StoreOptions,
        store::reader::Source as ReaderSource,
        testing::{Log, is_alone},
    };

    fn id() -> SessionId {
        SessionId::new("s").unwrap()
    }

    fn stored(path: &Path) -> Store {
        let mut store = Store::open(path, StoreOptions::default()).unwrap();
        let session = NewSession::new(id(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        store
    }

    /// Threads that each keep one reader of the store.
    struct Busy(Vec<mpsc::Sender<()>>);

    impl Busy {
        fn start<'scope>(scope: &'scope Scope<'scope, '_>, store: &'scope Store) -> Self {
            let (started, starts) = mpsc::channel();
            let ends = (0..MOST_IN_FILE).map(|_| {
                let (end, wait) = mpsc::channel::<()>();
                let started = started.clone();
                scope.spawn(move || {
                    store.read(|_| {
                        started.send(()).unwrap();
                        wait.recv().ok();
                        Ok(())
                    })
                });
                end
            });
            let busy = Self(ends.collect());
            for _ in &busy.0 {
                starts.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            busy
        }
    }

    /// LOCKF-012: `test_read_pool_exhaustion_warning.py` of Hermes. The texts are what Hermes wrote with a clock of its own.
    #[test]
    fn the_warning_about_full_pools_comes_once_each_minute() {
        let start = Instant::now();
        let path = Path::new(OsStr::from_bytes(b"/home/m\xff/.hermes/state.db"));
        let mut saturation = Saturation::default();
        let mut line = |seconds| saturation.line(path, start + Duration::from_secs(seconds));
        let expected = |more: &str| {
            format!(
                "read pool at capacity (8) for /home/m\\udcff/.hermes/state.db; serving this read from the locked writer \
                 connection, so it waits behind every in-flight write{more}. Sustained, this means long writes or slow \
                 storage (a network filesystem) are holding readers too. Logged at most once per 60s per database."
            )
        };
        assert_eq!(line(0), Some(expected("")));
        for seconds in [0, 0, 0, 0, 59] {
            assert_eq!(line(seconds), None);
        }
        let more = |count| {
            Some(expected(&format!(
                " ({count} more reads since the last warning)"
            )))
        };
        assert_eq!(line(60), more(5));
        assert_eq!(line(120), more(0));
    }

    /// LOCKF-012: `test_the_stats_line_waits_one_window_after_the_first_read` in `test_read_pool_stats.py` of Hermes.
    #[test]
    fn the_line_with_the_numbers_comes_once_each_minute() {
        let start = Instant::now();
        let path = Path::new(OsStr::from_bytes(b"/home/m\xff/.hermes/state.db"));
        let mut numbers = Numbers {
            reads: 31,
            most_in_use: 8,
            waits: 3,
            waited: Duration::from_millis(1250),
            longest_wait: Duration::from_micros(500_400),
            waits_without_reader: 2,
            reads_of_writer: 4,
            ..Numbers::new(start)
        };
        let mut line = |seconds| numbers.line(path, start + Duration::from_secs(seconds));
        let expected = "read pool stats for /home/m\\udcff/.hermes/state.db: reads=31 peak_in_use=8/8 waits=3 \
                        wait_total=1.250s wait_max=0.500s waits_unserved=2 writer_reads=4";
        assert_eq!(line(0), None);
        assert_eq!(line(59), None);
        assert_eq!(line(60).as_deref(), Some(expected));
        assert_eq!(line(119), None);
        assert_eq!(line(120).as_deref(), Some(expected));
    }

    /// LOCKF-013 and LOCKF-007: `test_read_pool_wait_and_tracking.py`, `test_no_locked_readers_gate.py` and
    /// `test_a_wait_served_by_a_returned_reader_is_counted` in `test_read_pool_stats.py` of Hermes.
    #[test]
    fn a_read_during_a_write_takes_a_reader_that_comes_back() {
        if !is_alone("store::pool::tests::a_read_during_a_write_takes_a_reader_that_comes_back") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path);
        let (writes, is_writing) = mpsc::channel();
        let (end_write, wait) = mpsc::channel::<()>();
        thread::scope(|scope| {
            let shared = &store;
            scope.spawn(move || {
                shared.write(|tx| {
                    tx.execute("UPDATE sessions SET title = 'new'", [])?;
                    writes.send(()).unwrap();
                    wait.recv().ok();
                    Ok(())
                })
            });
            is_writing.recv_timeout(Duration::from_secs(5)).unwrap();
            // The write is not complete, so a read does not see it.
            assert!(store.session(&id()).unwrap().is_some());

            let mut busy = Busy::start(scope, &store);
            let read = scope.spawn(|| store.session(&id()));
            // The read notes its wait only at the end, so nothing says that it began. An end of a reader before that
            // gives the same result.
            thread::sleep(Duration::from_millis(50));
            busy.0.pop();
            assert!(read.join().unwrap().unwrap().is_some());
            drop(end_write);
        });
        let budget = Budget::of(&path);
        let numbers = lock(&budget.numbers);
        assert_eq!(numbers.reads_of_writer, 0);
        assert_eq!(numbers.waits_without_reader, 0);
        // The end of the other read wakes this one.
        assert!(numbers.longest_wait < WAIT_FOR_CONNECTION);
        assert_eq!(numbers.most_in_use, 8);
        assert_eq!(numbers.in_use, 0);
    }

    fn slow_search(
        store: &Store,
        started: &mpsc::Sender<()>,
        end: &mpsc::Receiver<()>,
    ) -> Result<String, StoreError> {
        store.read(|conn| {
            started.send(()).unwrap();
            end.recv().ok();
            Ok(conn.query_one("SELECT id FROM sessions", [], |row| row.get(0))?)
        })
    }

    fn short_save(store: &Store) -> Result<(), StoreError> {
        store.write_for(Duration::from_millis(50), |_| Ok(()))
    }

    /// LOCKF-012 and LOCKF-013: `test_fallback_read_on_writer_lock_names_reader_in_writer_owner` in
    /// `test_read_pool_wait_and_tracking.py`, and `test_a_wait_that_runs_out_and_takes_the_writer_is_counted` in
    /// `test_read_pool_stats.py` of Hermes.
    #[test]
    fn a_read_without_a_reader_uses_the_writer_and_the_log_names_it() {
        if !is_alone(
            "store::pool::tests::a_read_without_a_reader_uses_the_writer_and_the_log_names_it",
        ) {
            return;
        }
        let log = Log::start();
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        // The disk of a Mac refuses a name with an unknown byte.
        let (name, shown): (&[u8], _) = if cfg!(target_os = "macos") {
            (b"state.db", "state.db")
        } else {
            (b"\xff.db", r"\udcff.db")
        };
        let path = root.join(OsStr::from_bytes(name));
        let store = stored(&path);
        thread::scope(|scope| {
            let busy = Busy::start(scope, &store);
            let (started, starts) = mpsc::channel();
            let (end, wait) = mpsc::channel::<()>();
            let reader = &store;
            let read = move || slow_search(reader, &started, &wait);
            let read = thread::Builder::new()
                .name("slow".to_owned())
                .spawn_scoped(scope, read)
                .unwrap();
            starts.recv_timeout(Duration::from_secs(5)).unwrap();
            let written = short_save(&store);
            let error = written.unwrap_err();
            assert!(matches!(error, StoreError::WriterInUse), "{error:?}");
            assert_eq!(error.sqlite_problem(), Some(SqliteProblem::Busy));
            drop(end);
            assert_eq!(read.join().unwrap().unwrap(), "s");
            drop(busy);
        });
        let budget = Budget::of(&path);
        let numbers = lock(&budget.numbers);
        assert_eq!((numbers.waits, numbers.waits_without_reader), (1, 1));
        assert_eq!(numbers.reads_of_writer, 1);
        assert!(numbers.longest_wait >= Duration::from_millis(500));

        let warnings = log.lines();
        let warnings: Vec<_> = warnings
            .iter()
            .filter(|line| line.starts_with("WARNING"))
            .collect();
        let [full, owner] = warnings[..] else {
            panic!("{warnings:#?}");
        };
        let full_starts = format!(
            "WARNING hermes_state: read pool at capacity (8) for {}/{shown};",
            root.display()
        );
        assert!(full.starts_with(&full_starts), "{full}");
        let owner_starts = format!(
            "WARNING hermes_state: {shown}: in-process writer mutex unavailable within write patience for \
             tests:short_save on thread 'store::pool::tests::a_read_without_a_reader_uses_the_writer_and_the_log_names_it'; \
             held by thread 'slow' in tests:slow_search (held for "
        );
        assert!(owner.starts_with(&owner_starts), "{owner}");
    }

    fn writer_reads(path: &Path) -> u64 {
        lock(&Budget::of(path).numbers).reads_of_writer
    }

    fn read_wait(store: &Store) -> i64 {
        let read = |conn: &Connection| {
            Ok(conn.pragma_query_value(None, "busy_timeout", |row| row.get(0))?)
        };
        store.read(read).unwrap()
    }

    /// LOCKF-010: `test_read_conn_returned_to_pool_and_reused` and `test_close_returns_every_permit` in
    /// `test_holder_read_conn_pool.py` of Hermes.
    #[test]
    fn a_closed_reader_gives_its_place_back() {
        if !is_alone("store::pool::tests::a_closed_reader_gives_its_place_back") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let first = stored(&path);
        // The next read has the same connection.
        first
            .read(|conn| Ok(conn.busy_timeout(Duration::from_millis(321))?))
            .unwrap();
        assert_eq!(read_wait(&first), 321);
        for _ in 0..=MOST_IN_PROGRAM {
            let store = Store::open_alone(&path, StoreOptions::default()).unwrap();
            assert_eq!(read_wait(&store), 5_000);
            store.close().unwrap();
        }
        assert_eq!(writer_reads(&path), 0);
    }

    /// LOCKF-010: `test_read_open_failure_backs_off_but_recovers` in `test_holder_read_conn_pool.py` of Hermes.
    #[test]
    fn a_reader_that_does_not_open_gets_no_new_try_at_once() {
        if !is_alone("store::pool::tests::a_reader_that_does_not_open_gets_no_new_try_at_once") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path);
        let away = home.path().join("away.db");
        fs::rename(&path, &away).unwrap();
        assert!(store.session(&id()).unwrap().is_some());
        fs::rename(&away, &path).unwrap();
        assert!(store.session(&id()).unwrap().is_some());
        assert_eq!(writer_reads(&path), 2);
    }

    /// LOCKF-007: `test_read_degraded_to_the_writer_connection_refuses_contention` in `test_holder_lock_bounds.py` of
    /// Hermes.
    #[test]
    fn a_read_does_not_wait_for_ever_for_a_slow_write() {
        if !is_alone("store::pool::tests::a_read_does_not_wait_for_ever_for_a_slow_write") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let store = stored(&home.path().join("state.db"));
        thread::scope(|scope| {
            let busy = Busy::start(scope, &store);
            store
                .write(|_| {
                    let read = scope.spawn(|| store.session(&id())).join().unwrap();
                    let error = read.unwrap_err();
                    assert_eq!(error.sqlite_problem(), Some(SqliteProblem::Busy));
                    assert_eq!(
                        error.to_string(),
                        "database is locked (writer mutex unavailable for a read of state.db after 5s)"
                    );
                    Ok(())
                })
                .unwrap();
            drop(busy);
            assert!(store.session(&id()).unwrap().is_some());
        });
    }

    /// LOCKF-010: `test_reads_are_still_correct_under_concurrency` in `test_holder_read_conn_pool.py` of Hermes, and
    /// `test_the_peak_never_exceeds_the_pool_when_readers_change_hands` in `test_read_pool_stats.py`.
    #[test]
    fn many_reads_at_the_same_time_are_correct() {
        const THREADS: usize = 2 * MOST_IN_FILE;
        const READS: i64 = 100;
        if !is_alone("store::pool::tests::many_reads_at_the_same_time_are_correct") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path);
        let start = Barrier::new(THREADS + 1);
        thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    start.wait();
                    let mut last = 0;
                    for _ in 0..READS {
                        // Both values change in one write, so a read that mixes two states finds a difference.
                        let (one, other) = store
                            .read(|conn| {
                                Ok(conn.query_one(
                                    "SELECT message_count, tool_call_count FROM sessions",
                                    [],
                                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                                )?)
                            })
                            .unwrap();
                        assert_eq!(one, other);
                        assert!(one >= last, "{one} after {last}");
                        last = one;
                    }
                });
            }
            start.wait();
            for number in 1..=READS {
                store
                    .write(|tx| {
                        tx.execute(
                            "UPDATE sessions SET message_count = ?1, tool_call_count = ?1",
                            [number],
                        )?;
                        Ok(())
                    })
                    .unwrap();
            }
        });
        let budget = Budget::of(&path);
        let numbers = lock(&budget.numbers);
        assert!(numbers.most_in_use <= MOST_IN_FILE);
        assert_eq!(numbers.in_use, 0);
        assert_eq!(numbers.reads + numbers.reads_of_writer, 1600);
    }

    /// DBF-010: `test_duplicate_handles_on_one_path_are_reported`,
    /// `test_read_only_handles_do_not_count_toward_the_duplicate_writer_warning` and
    /// `test_closed_handles_do_not_count_toward_duplicate_writer_warning` in `test_holder_read_conn_pool.py` of Hermes.
    #[test]
    fn many_stores_of_their_own_on_one_file_give_one_warning() {
        if !is_alone("store::pool::tests::many_stores_of_their_own_on_one_file_give_one_warning") {
            return;
        }
        let log = Log::start();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open_as = |name| {
            let options = StoreOptions {
                opened_by: Some(name),
                ..StoreOptions::default()
            };
            Store::open_alone(&path, options).unwrap()
        };
        let line = line!() - 2;
        let open = || open_as("open_extra_handle");
        let first = open_as("db");
        // Something can still have a closed store.
        let closed: Vec<_> = (0..USUAL_STORES)
            .map(|_| {
                let store = open();
                let holder = Arc::clone(&store.lease.lock().unwrap().holder);
                store.close().unwrap();
                holder
            })
            .collect();
        let readers: Vec<_> = (0..=USUAL_STORES)
            .map(|_| Reader::open(&path, &StoreOptions::default(), ReadOptions::default()).unwrap())
            .collect();
        let mut more: Vec<_> = (1..USUAL_STORES).map(|_| open()).collect();
        assert!(
            !log.lines()
                .iter()
                .any(|line| line.contains("live SessionDB"))
        );
        more.extend([open(), open()]);
        let lines = log.lines();
        let warnings: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("live SessionDB"))
            .collect();
        let site = format!("pool.open_extra_handle:{line}");
        let expected = format!(
            "WARNING hermes_state: 5 live SessionDB handles on {} in this process; each holds its own writer connection \
             (read connections are capped at 8 for the file). A long-lived process should share one handle per path. \
             Created at: pool.db:{line}, {site}, {site}, {site}, {site}",
            path.display()
        );
        assert_eq!(warnings, [&expected]);
        drop((first, closed, readers, more));
    }

    fn has_own_connection(reader: &Reader) -> bool {
        matches!(reader.source, ReaderSource::Alone { .. })
    }

    /// LOCKF-017: `tests/persistence_sqlite/test_open_long_read.py` of Hermes.
    #[test]
    fn a_long_read_has_its_own_connection_while_there_is_room() {
        if !is_alone("store::pool::tests::a_long_read_has_its_own_connection_while_there_is_room") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path);
        let mut readers: Vec<_> = (0..4).map(|_| store.long_reader().unwrap()).collect();
        assert!(readers.iter().all(has_own_connection));
        let fifth = store.long_reader().unwrap();
        assert!(!has_own_connection(&fifth));
        readers.push(fifth);

        // All of them answer during a write, and the write does not wait for them.
        store
            .write(|tx| {
                tx.execute("UPDATE sessions SET title = 'new'", [])?;
                for reader in &readers {
                    let title: Option<String> = reader.read(|conn| {
                        Ok(conn.query_one("SELECT title FROM sessions", [], |row| row.get(0))?)
                    })?;
                    assert_eq!(title, None);
                }
                Ok(())
            })
            .unwrap();
        readers.remove(0);
        assert!(has_own_connection(&store.long_reader().unwrap()));
        drop(readers);
        assert_eq!(Budget::of(&path).long_reads.load(Ordering::Acquire), 0);
        assert_eq!(*lock(&LONG_READS_THAT_OPEN), 0);
    }

    /// LOCKF-017: `test_a_failed_side_reader_open_yields_the_store_and_keeps_the_last_init_error`,
    /// `test_a_delete_journal_store_yields_the_store` and
    /// `test_a_store_file_replaced_by_a_delete_journal_file_gets_no_side_reader` of the same file. DBF-007:
    /// `test_a_failed_open_is_the_last_open_failure_the_notice_names` in `test_holder_lifecycle.py`.
    #[test]
    fn a_long_read_without_its_own_connection_keeps_the_last_error() {
        if !is_alone(
            "store::pool::tests::a_long_read_without_its_own_connection_keeps_the_last_error",
        ) {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        assert_eq!(Store::last_open_error(), None);
        let missing = Reader::open(&path, &StoreOptions::default(), ReadOptions::default());
        assert_eq!(
            missing.unwrap_err().to_string(),
            "unable to open database file"
        );
        let first_error = Some("OperationalError: unable to open database file");
        assert_eq!(Store::last_open_error().as_deref(), first_error);

        let store = stored(&path);
        let other = home.path().join("other.db");
        Connection::open(&other)
            .unwrap()
            .execute_batch("CREATE TABLE t (x)")
            .unwrap();
        let saved = home.path().join("saved.db");
        fs::hard_link(&path, &saved).unwrap();
        fs::rename(&other, &path).unwrap();
        assert!(!has_own_connection(&store.long_reader().unwrap()));
        fs::rename(&saved, &path).unwrap();
        assert!(has_own_connection(&store.long_reader().unwrap()));
        assert_eq!(Store::last_open_error().as_deref(), first_error);
        assert_eq!(
            Notices::new("research", home.path(), "~/.hermes").store_unavailable(None, true),
            "ferrmes can't open its session history right now: the session database could not be opened. Sessions will \
             not be saved until this is fixed. Run `ferrmes -p research doctor --fix` to diagnose and repair.\nDetails: \
             OperationalError: unable to open database file",
        );

        // An open that works keeps the error, and the next one that fails has its place.
        let text = home.path().join("text.db");
        fs::write(&text, "no database ".repeat(100)).unwrap();
        Reader::open(&text, &StoreOptions::default(), ReadOptions::default()).unwrap_err();
        assert_eq!(
            Store::last_open_error().as_deref(),
            Some("DatabaseError: file is not a database"),
        );
    }

    /// LOCKF-017: `test_low_descriptor_headroom_yields_the_store_without_opening_a_reader` of the same file.
    #[test]
    fn a_program_with_many_open_files_opens_no_more_readers() {
        let count = OpenFiles::Count(100);
        assert!(!count.has_room_for(FILES_OF_LONG_READ, Some(165)));
        assert!(count.has_room_for(FILES_OF_LONG_READ, Some(166)));
        assert!(count.has_room_for(1, Some(165)));
        assert!(!OpenFiles::Full.has_room_for(1, Some(1000)));
        assert!(OpenFiles::Unknown.has_room_for(1, Some(1)));
        assert!(OpenFiles::Full.has_room_for(1, None));
    }
}
