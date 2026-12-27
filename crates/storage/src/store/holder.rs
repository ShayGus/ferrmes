//! One open `state.db` of this program: the connection that writes, and the readers beside it.
//!
//! All users of a file share one holder. The [registry](super::registry) knows which one, and closes it after the last
//! user.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use rusqlite::Connection;
use tracing::{debug, warn};

use crate::{
    StoreError, StoreOptions,
    error::sqlite_message,
    files::live::LiveConnection,
    hermes_format::{LOG, show_path},
    search_index::{SearchIndex, SharedUsable},
};

use super::{
    guard::Guard,
    last_open_error,
    open::{Opened, connect, copy_log, open_file},
    pool::{Pool, WAIT_TO_READ},
    reader::with_retries,
    test_run,
    turn::{Creator, Site, Turn, Turns},
};

/// How long a read waits for the connection that writes, if no reader is free.
const WAIT_FOR_WRITER: Duration = Duration::from_secs(5);

/// What stays when the connection closes. A new connection goes on with it.
#[derive(Debug)]
pub(super) struct State {
    pub(super) guard: Guard,
    pub(super) index: SearchIndex,
}

#[derive(Debug)]
struct Slot {
    /// `None` after a close.
    conn: Option<LiveConnection>,
    state: State,
}

/// The connection that writes, for the one that has the turn.
pub(super) struct Writer<'a> {
    pub(super) conn: &'a mut LiveConnection,
    pub(super) state: &'a mut State,
}

#[derive(Debug)]
pub(crate) struct Holder {
    path: PathBuf,
    options: StoreOptions,
    /// The number in the header of the file. Another file in its place has another one.
    number: Option<u32>,
    turns: Turns,
    /// Only the one that has the turn looks into it, so nobody waits here.
    slot: Mutex<Slot>,
    pub(super) writes: AtomicU64,
    usable_index: SharedUsable,
    pool: Arc<Pool>,
    /// The registry lends it. After that, the next use of a store takes another holder.
    is_shared: AtomicBool,
    /// The stop of the program closed it, and not the last user or a deleted profile.
    pub(super) was_stopped: AtomicBool,
    /// It takes the place of a holder that the stop closed. The first use says so in the log.
    pub(super) has_notice: AtomicBool,
}

impl Holder {
    pub(super) fn open(
        wait: Duration,
        path: &Path,
        options: StoreOptions,
        creator: Creator,
    ) -> Result<Self, StoreError> {
        test_run::check(path)?;
        let (opened, number) = open_file(wait, path, &options)
            .inspect_err(|error| super::release_on_full(error, options.home.as_deref()))
            .inspect_err(last_open_error::note)?;
        let Opened {
            conn,
            index,
            uses_log,
        } = opened;
        let guard = Guard::new(path, number, uses_log);
        let pool = Pool::new(path, options.database.clone(), uses_log);
        pool.join(creator);
        Ok(Self {
            path: path.to_owned(),
            options,
            number: guard.number(),
            turns: Turns::new(path),
            usable_index: index.usable(),
            slot: Mutex::new(Slot {
                conn: Some(conn),
                state: State { guard, index },
            }),
            writes: AtomicU64::new(0),
            pool,
            is_shared: AtomicBool::new(false),
            was_stopped: AtomicBool::new(false),
            has_notice: AtomicBool::new(false),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn is_shared(&self) -> bool {
        self.is_shared.load(Ordering::Acquire)
    }

    pub(super) fn set_shared(&self, is_shared: bool) {
        self.is_shared.store(is_shared, Ordering::Release);
    }

    /// Whether the file has a write-ahead log, so that readers have connections of their own.
    pub(super) fn uses_log(&self) -> bool {
        self.pool.is_in_use()
    }

    /// Which search indexes a read can use. It does not wait for a write.
    pub(super) fn usable_index(&self) -> &SharedUsable {
        &self.usable_index
    }

    pub(super) fn pool(&self) -> &Pool {
        &self.pool
    }

    pub(super) fn number(&self) -> Option<u32> {
        self.number
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says one time that the store was closed under its user, and that it is open again.
    pub(super) fn say_notice(&self, work: &str) {
        if self.has_notice.swap(false, Ordering::AcqRel) {
            log_reopen(&self.path, work);
        }
    }

    /// Does work with the connection that writes. A holder that somebody closed in the meantime opens again.
    pub(super) fn with_writer<T>(
        &self,
        _turn: &Turn<'_>,
        reopens_for: &'static str,
        work: impl FnOnce(Writer<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        let conn = match conn {
            Some(conn) => conn,
            none => none.insert(self.reopen(state, reopens_for)?),
        };
        work(Writer { conn, state })
    }

    /// The same as [`with_writer`](Self::with_writer), after a wait for the turn that has no end.
    pub(super) fn with_free_writer<T>(
        &self,
        reopens_for: &'static str,
        work: impl FnOnce(Writer<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let turn = self.turns.wait(None);
        self.with_writer(&turn, reopens_for, work)
            .inspect_err(|error| super::release_on_full(error, self.options.home.as_deref()))
    }

    /// Does work with the connection that writes, if it is open.
    pub(super) fn with_open_writer<T>(&self, work: impl FnOnce(Writer<'_>) -> T) -> Option<T> {
        self.with_open_writer_of(&self.turns.wait(None), work)
    }

    pub(super) fn with_open_writer_of<T>(
        &self,
        _turn: &Turn<'_>,
        work: impl FnOnce(Writer<'_>) -> T,
    ) -> Option<T> {
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        conn.as_mut().map(|conn| work(Writer { conn, state }))
    }

    pub(super) fn turns(&self) -> &Turns {
        &self.turns
    }

    /// Whether a write is safe. A holder that somebody closed has no connection to stop, and it can open again.
    pub(super) fn check(&self, _turn: &Turn<'_>) -> Result<(), StoreError> {
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        state.guard.check(conn.as_deref())
    }

    pub(super) fn check_file(&self) -> Result<(), StoreError> {
        let _turn = self.turns.wait(None);
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        state.guard.check_file(conn.as_deref())
    }

    pub(super) fn stop_for_damage(&self, cause: String) -> StoreError {
        let _turn = self.turns.wait(None);
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        state.guard.stop_for_damage(conn.as_deref(), cause)
    }

    /// A close happened while somebody still had work. No table is made here: others can close at the same time. The texts
    /// are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    fn reopen(&self, state: &mut State, work: &'static str) -> Result<LiveConnection, StoreError> {
        let path = show_path(&self.path);
        if let Some(cause) = state.guard.damage_of_this_file() {
            let refused = format!(
                "state.db connection for {path} is quarantined after structural corruption; refusing to reopen for a \
                 {work} after close(). "
            );
            return Err(StoreError::ReopenRefused(refused, cause));
        }
        state.guard.check_file(None)?;
        log_reopen(&self.path, work);
        let (conn, uses_log) =
            connect(&self.path, &self.options).map_err(|reason| StoreError::ReopenFailed {
                work,
                reason: Box::new(reason),
            })?;
        self.pool.set_in_use(uses_log);
        state.guard.go_on(uses_log);
        Ok(conn)
    }

    /// See [`Store::read`](super::Store::read).
    pub(super) fn read<T>(
        &self,
        wait: Option<Duration>,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.read_untranslated(wait, work)
            .inspect_err(|error| super::release_on_full(error, self.options.home.as_deref()))
    }

    /// See [`Store::read_once`](super::Store::read_once).
    pub(super) fn read_once<T>(
        &self,
        wait: Option<Duration>,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.read_once_untranslated(wait, work)
            .inspect_err(|error| super::release_on_full(error, self.options.home.as_deref()))
    }

    /// Search can handle a failed read and only gives back the reserve if the whole search fails.
    pub(super) fn read_untranslated<T>(
        &self,
        wait: Option<Duration>,
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let site = Site::of(&work);
        with_retries(&self.path, || self.try_read(wait, site, &mut work))
    }

    pub(super) fn read_once_untranslated<T>(
        &self,
        wait: Option<Duration>,
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.try_read(wait, Site::of(&work), &mut work)
    }

    fn try_read<T>(
        &self,
        wait: Option<Duration>,
        site: Site,
        work: &mut impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.say_notice("read");
        let with_reader = |conn: &Connection| with_wait(conn, wait, &mut *work);
        if let Some(result) = self.pool.with_reader(with_reader) {
            return result;
        }
        let turn = self.turns.wait_for(WAIT_FOR_WRITER, Some(site));
        let turn = turn.ok_or_else(|| StoreError::WriterInUseForRead {
            file: show_path(self.path.file_name().unwrap_or_default()).to_string(),
            waited: WAIT_FOR_WRITER,
        })?;
        self.with_writer(&turn, "read", |writer| {
            self.pool.budget().note_read_of_writer();
            // Without a log, the commit of another program stops a read. With a log, nothing does.
            let wait = wait.or((!self.uses_log()).then_some(WAIT_TO_READ));
            with_wait(writer.conn, wait, work)
        })
    }

    /// Ends the readers and the connection that writes. After an error, the connection stays: a deleted log has messages
    /// that are nowhere else, and it goes away with the connection.
    pub(super) fn close(&self) -> Result<(), StoreError> {
        self.pool.close();
        let _turn = self.turns.wait(None);
        let mut slot = self.slot();
        let Slot { conn, state } = &mut *slot;
        if let Some(open) = conn {
            if state.guard.settle(open)?
                && let Err(error) = copy_log(open)
            {
                let error = sqlite_message(&error);
                debug!(target: LOG, "WAL checkpoint (PASSIVE) at close failed: {error}");
            }
            // Before the close: see `RangeLocks::release`.
            state.guard.release_locks();
            *conn = None;
            state.guard.forget_log();
        }
        self.pool.leave();
        Ok(())
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        // The log has the reason, and nobody is left who could try again.
        self.close().ok();
    }
}

fn log_reopen(path: &Path, work: &str) {
    warn!(
        target: LOG,
        "state.db connection for {} was closed while a {work} was still in flight — reopening (teardown/worker race, \
         #94736)",
        show_path(path),
    );
}

/// Does work with another wait for locks, if there is one, and gives the connection its own wait back.
pub(super) fn with_wait<T>(
    conn: &Connection,
    wait: Option<Duration>,
    work: &mut impl FnMut(&Connection) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let Some(wait) = wait else {
        return work(conn);
    };
    let previous = conn.pragma_query_value(None, "busy_timeout", |row| row.get::<_, u64>(0))?;
    conn.busy_timeout(wait)?;
    let result = work(conn);
    // Hermes goes on without it too.
    conn.busy_timeout(Duration::from_millis(previous)).ok();
    result
}
