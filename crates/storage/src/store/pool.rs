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
    hermes_format::LOG,
    journal::apply_settings,
};

use super::{open::LABEL, turn::Site};

/// How long a read waits for the commit of another program.
pub(super) const WAIT_TO_READ: Duration = Duration::from_secs(5);
const MOST_IN_FILE: usize = 8;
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
                    self.path.display(),
                    sqlite_message(&error),
                );
                None
            }
        }
    }

    fn connect(&self) -> rusqlite::Result<LiveConnection> {
        let conn = LiveConnection::read_only(&self.path)?;
        conn.busy_timeout(WAIT_TO_READ)?;
        apply_settings(&conn, LABEL, &self.settings)?;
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
    pub(super) fn join(self: &Arc<Self>, site: Site) {
        let mut members = lock(&self.budget.members);
        members.list.push((Arc::downgrade(self), site));
        members
            .list
            .retain(|(member, _)| member.strong_count() > 0);
        let count = members.list.len();
        if count <= USUAL_STORES || mem::replace(&mut members.has_warned, true) {
            return;
        }
        let mut sites: Vec<_> = members
            .list
            .iter()
            .map(|(_, site)| site.to_string())
            .collect();
        drop(members);
        sites.sort();
        warn!(
            target: LOG,
            "{count} live SessionDB handles on {} in this process; each holds its own writer connection (read \
             connections are capped at {MOST_IN_FILE} for the file). A long-lived process should share one handle per \
             path. Created at: {}",
            self.path.display(),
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
}

#[derive(Debug, Default)]
struct Members {
    list: Vec<(Weak<Pool>, Site)>,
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
            path.display(),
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
            path.display(),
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
