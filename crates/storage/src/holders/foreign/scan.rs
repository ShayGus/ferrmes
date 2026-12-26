//! One search through the open files of all programs, for all stores of this program that ask at the same time.
//!
//! macOS can block for ever when it looks at an open file, for example at one on a network disk that is gone. Nothing can
//! end such a call. So a thread of its own does the search, and each store waits for a limited time and then goes on. The
//! rules are those of `darwinfds.py` of Hermes.
//!
//! Hermes also begins again in the child of a fork. A Rust program with threads makes no such child: each program that
//! this one starts is a new one.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use tracing::{debug, warn};

use crate::{
    files::FileId,
    hermes_format::{LOG, show_path},
};

/// How long a store waits. A search that ran for so long is late.
#[cfg(target_os = "macos")]
const BUDGET: Duration = Duration::from_secs(5);
/// How long nobody searches again after a late search.
const PAUSE: Duration = Duration::from_secs(1);

/// An open file of a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OpenFile {
    pub(super) pid: u32,
    /// Its name now, or its last one if somebody removed it.
    pub(super) name: String,
    /// The name without a difference between large and small letters.
    pub(super) key: String,
    pub(super) id: FileId,
}

/// Shows each open file to the function that it gets.
type Walk = dyn Fn(&mut dyn FnMut(OpenFile)) -> Result<(), String> + Send + Sync;
/// Whether an open file is no longer the one at this path.
type Judge = dyn Fn(FileId, &Path) -> bool + Send + Sync;
type Start = dyn Fn(Box<dyn FnOnce() + Send>) -> io::Result<()> + Send + Sync;

/// The files that one store asks for: for each key the path.
pub(super) type Watched = HashMap<String, PathBuf>;

struct Request {
    watched: Watched,
    judge: Box<Judge>,
    found: Mutex<Vec<OpenFile>>,
    /// Gets one message when the verdict is complete.
    done: Sender<Result<(), String>>,
}

/// One search. It gives a complete verdict to the stores that asked before it began, and a part of one to those that
/// came later.
struct Pass {
    started: Instant,
    /// The first ones asked before the search began.
    requests: Vec<Arc<Request>>,
    complete: usize,
    is_done: bool,
    is_late: bool,
    /// Only the first store that goes on without this search writes a warning.
    is_skip_logged: bool,
}

#[derive(Default)]
struct State {
    current: Option<Pass>,
    /// They came during a search, so a clean verdict for them needs the next one.
    queued: Vec<Arc<Request>>,
    next_try: Option<Instant>,
}

struct Parts {
    walk: Box<Walk>,
    start: Box<Start>,
    budget: Duration,
    state: Mutex<State>,
}

pub(super) struct Scan(Arc<Parts>);

impl Scan {
    #[cfg(target_os = "macos")]
    pub(super) fn new(
        walk: impl Fn(&mut dyn FnMut(OpenFile)) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self::with(walk, BUDGET, |work| {
            thread::Builder::new().spawn(work).map(|_| ())
        })
    }

    fn with(
        walk: impl Fn(&mut dyn FnMut(OpenFile)) -> Result<(), String> + Send + Sync + 'static,
        budget: Duration,
        start: impl Fn(Box<dyn FnOnce() + Send>) -> io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Parts {
            walk: Box::new(walk),
            start: Box::new(start),
            budget,
            state: Mutex::default(),
        }))
    }

    /// The open files with a watched name that the judge does not find there any more. Without a verdict in time this
    /// says that there is none, and writes a warning.
    pub(super) fn holders(
        &self,
        database: &Path,
        watched: Watched,
        judge: impl Fn(FileId, &Path) -> bool + Send + Sync + 'static,
    ) -> Result<Vec<OpenFile>, String> {
        let parts = &self.0;
        let arrived = Instant::now();
        let (done, verdict) = channel();
        let request = Arc::new(Request {
            watched,
            judge: Box::new(judge),
            found: Mutex::default(),
            done,
        });
        if let Err((reason, is_first)) = parts.join(&request, arrived) {
            let shown = show_path(database);
            // A search that never ends would write a warning at each open.
            if is_first {
                warn!(target: LOG, "deleted-WAL holder scan skipped for {shown}: {reason}; continuing fail-open");
            } else {
                debug!(target: LOG, "deleted-WAL holder scan skipped for {shown}: {reason}; continuing fail-open");
            }
            return Ok(Vec::new());
        }
        let rest = parts.budget.saturating_sub(arrived.elapsed());
        let end = verdict
            .recv_timeout(rest)
            .ok()
            .or_else(|| parts.give_up(&request, &verdict));
        // The search looked at each of them, so they count also when it does not come to its end.
        let found = lock(&request.found).clone();
        match end {
            _ if !found.is_empty() => Ok(found),
            Some(end) => end.map(|()| found),
            None => {
                warn!(
                    target: LOG,
                    "deleted-WAL holder scan timed out after {:.1}s for {}; continuing fail-open",
                    parts.budget.as_secs_f64(),
                    show_path(database),
                );
                Ok(found)
            }
        }
    }
}

impl Parts {
    /// Begins a search for the store, or lets it wait for one. An error says why nobody searches now, and if this store
    /// is the first one that hears it.
    fn join(
        self: &Arc<Self>,
        request: &Arc<Request>,
        arrived: Instant,
    ) -> Result<(), (&'static str, bool)> {
        let mut state = lock(&self.state);
        let is_paused = state.next_try.is_some_and(|next| Instant::now() < next);
        let running = state.current.as_mut().filter(|pass| !pass.is_done);
        let reason = match running {
            Some(pass) if pass.is_late => "an earlier scan is still running past its budget",
            _ if is_paused => "a scan timed out moments ago",
            Some(pass) => {
                pass.requests.push(request.clone());
                state.queued.push(request.clone());
                return Ok(());
            }
            None => {
                self.begin(&mut state, vec![request.clone()], arrived);
                return Ok(());
            }
        };
        let is_logged = state
            .current
            .as_mut()
            .is_some_and(|pass| std::mem::replace(&mut pass.is_skip_logged, true));
        Err((reason, !is_logged))
    }

    fn begin(self: &Arc<Self>, state: &mut State, requests: Vec<Arc<Request>>, started: Instant) {
        let parts = self.clone();
        if let Err(error) = (self.start)(Box::new(move || parts.run())) {
            debug!(target: LOG, "deleted-WAL holder walk did not start: {error}");
            for request in requests {
                request.finish(Err(error.to_string()));
            }
            return;
        }
        state.current = Some(Pass {
            started,
            complete: requests.len(),
            requests,
            is_done: false,
            is_late: false,
            is_skip_logged: false,
        });
    }

    fn run(self: &Arc<Self>) {
        let end = (self.walk)(&mut |file| {
            for request in self.interested(&file.key) {
                let path = &request.watched[&file.key];
                if (request.judge)(file.id, path) {
                    lock(&request.found).push(file.clone());
                }
            }
        });
        if let Err(error) = &end {
            debug!(target: LOG, "deleted-WAL holder walk failed: {error}");
        }
        self.finish(&end);
    }

    /// The list can grow during the search, so this looks at it for each open file.
    fn interested(&self, key: &str) -> Vec<Arc<Request>> {
        let state = lock(&self.state);
        let requests = state.current.iter().flat_map(|pass| &pass.requests);
        requests
            .filter(|request| request.watched.contains_key(key))
            .cloned()
            .collect()
    }

    /// Ends the search and begins the next one in one step, so that no store comes between them.
    fn finish(self: &Arc<Self>, end: &Result<(), String>) {
        let mut state = lock(&self.state);
        let State {
            current, queued, ..
        } = &mut *state;
        let Some(pass) = current else {
            return;
        };
        pass.is_done = true;
        let late = pass.requests.split_off(pass.complete);
        for request in pass.requests.drain(..) {
            request.finish(end.clone());
        }
        for request in late {
            if !lock(&request.found).is_empty() {
                queued.retain(|waiting| !Arc::ptr_eq(waiting, &request));
                request.finish(Ok(()));
            }
        }
        if !queued.is_empty() {
            let queued = std::mem::take(queued);
            self.begin(&mut state, queued, Instant::now());
        }
    }

    /// The time of a store is over. Returns the verdict if it came in the last moment.
    fn give_up(
        &self,
        request: &Arc<Request>,
        verdict: &Receiver<Result<(), String>>,
    ) -> Option<Result<(), String>> {
        let mut state = lock(&self.state);
        if let Ok(end) = verdict.try_recv() {
            return Some(end);
        }
        state
            .queued
            .retain(|waiting| !Arc::ptr_eq(waiting, request));
        // A store can lose its time behind a slow search. The new search after that one is not late.
        let late = state
            .current
            .as_mut()
            .filter(|pass| !pass.is_done && pass.started.elapsed() >= self.budget);
        if let Some(pass) = late {
            pass.is_late = true;
            state.next_try = Some(Instant::now() + PAUSE);
        }
        None
    }
}

impl Request {
    fn finish(&self, end: Result<(), String>) {
        // A store that gave up does not listen any more.
        self.done.send(end).ok();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The cases of `test_state_db_darwin_fd_scan_hang.py`. Each one has its own search in place of the one of macOS.
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::testing::{Log, is_alone};

    use super::*;

    /// A test that needs the end of this time waits for it. All others are done long before.
    const LONG: Duration = Duration::from_secs(60);
    const SHORT: Duration = Duration::from_millis(100);
    const ID: FileId = FileId {
        device: 0xDEAD,
        inode: 0xBEEF,
    };

    fn thread(work: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        thread::Builder::new().spawn(work).map(|_| ())
    }

    fn open_file(name: &str) -> OpenFile {
        OpenFile {
            pid: 4242,
            name: name.to_owned(),
            key: name.to_owned(),
            id: ID,
        }
    }

    fn ask(scan: &Scan, name: &str) -> Result<Vec<OpenFile>, String> {
        let watched = Watched::from([(name.to_owned(), name.into())]);
        scan.holders(Path::new("state.db"), watched, |id, path| {
            id == ID && !path.exists()
        })
    }

    fn state(scan: &Scan) -> MutexGuard<'_, State> {
        lock(&scan.0.state)
    }

    fn wait_until(scan: &Scan, is_true: impl Fn(&State) -> bool) {
        let end = Instant::now() + LONG;
        while !is_true(&state(scan)) {
            assert!(Instant::now() < end);
            thread::yield_now();
        }
    }

    /// The number of searches, and a door that the first one waits for.
    fn blocked(
        budget: Duration,
        after_door: impl Fn(usize, &mut dyn FnMut(OpenFile)) + Send + Sync + 'static,
    ) -> (Scan, Arc<AtomicUsize>, Sender<()>) {
        let (door, opened) = channel();
        let count = Arc::new(AtomicUsize::new(0));
        let (walks, opened) = (count.clone(), Mutex::new(opened));
        let walk = move |show: &mut dyn FnMut(OpenFile)| {
            let number = walks.fetch_add(1, Ordering::SeqCst);
            if number == 0 {
                lock(&opened).recv().ok();
            }
            after_door(number, show);
            Ok(())
        };
        (Scan::with(walk, budget, thread), count, door)
    }

    fn walks(count: &AtomicUsize) -> usize {
        count.load(Ordering::SeqCst)
    }

    #[test]
    fn a_search_that_hangs_does_not_stop_the_store() {
        const TEST: &str =
            "holders::foreign::scan::tests::a_search_that_hangs_does_not_stop_the_store";
        if !is_alone(TEST) {
            return;
        }
        let log = Log::start();
        let (scan, count, door) = blocked(SHORT, |_, _| ());
        assert_eq!(ask(&scan, "log"), Ok(vec![]));
        // The search is still there, so nobody begins another one. Only the first store writes a warning.
        state(&scan).next_try = None;
        for _ in 0..2 {
            assert_eq!(ask(&scan, "log"), Ok(vec![]));
        }
        assert_eq!(walks(&count), 1);
        door.send(()).unwrap();
        wait_until(&scan, |state| state.current.as_ref().unwrap().is_done);
        // The pause goes on after its end. The two stores before are already in the log.
        state(&scan).next_try = Some(Instant::now() + LONG);
        assert_eq!(ask(&scan, "log"), Ok(vec![]));
        assert_eq!(walks(&count), 1);
        state(&scan).next_try = Some(Instant::now());
        assert_eq!(ask(&scan, "log"), Ok(vec![]));
        assert_eq!(walks(&count), 2);
        let skipped = "deleted-WAL holder scan skipped for state.db";
        assert_eq!(
            log.lines(),
            [
                "WARNING hermes_state: deleted-WAL holder scan timed out after 0.1s for state.db; continuing fail-open"
                    .to_owned(),
                format!("WARNING hermes_state: {skipped}: an earlier scan is still running past its budget; continuing fail-open"),
                format!("DEBUG hermes_state: {skipped}: an earlier scan is still running past its budget; continuing fail-open"),
                format!("DEBUG hermes_state: {skipped}: a scan timed out moments ago; continuing fail-open"),
            ]
        );
    }

    #[test]
    fn a_search_finds_only_the_files_that_the_store_asks_for() {
        let home = tempfile::tempdir().unwrap();
        let there = home.path().join("there");
        std::fs::write(&there, "").unwrap();
        let there = there.to_str().unwrap().to_owned();
        let names = [there.clone(), "log".to_owned(), "other".to_owned()];
        let walk = move |show: &mut dyn FnMut(OpenFile)| {
            for name in &names {
                show(open_file(name));
            }
            Ok(())
        };
        let scan = Scan::with(walk, LONG, thread);
        assert_eq!(ask(&scan, "log"), Ok(vec![open_file("log")]));
        assert_eq!(ask(&scan, &there), Ok(vec![]));
        assert_eq!(ask(&scan, "missing"), Ok(vec![]));
        // Nobody waits any more, so no search goes on.
        assert!(state(&scan).current.as_ref().unwrap().is_done);
    }

    /// Two stores: the first one begins a search, and the second one comes while it runs. Returns what each one finds.
    fn two_stores(scan: &Scan, door: &Sender<()>) -> [Vec<OpenFile>; 2] {
        thread::scope(|scope| {
            let first = scope.spawn(|| ask(scan, "first").unwrap());
            wait_until(scan, |state| state.current.is_some());
            let second = scope.spawn(|| ask(scan, "second").unwrap());
            wait_until(scan, |state| state.queued.len() == 1);
            assert!(!second.is_finished());
            door.send(()).unwrap();
            [first, second].map(|store| store.join().unwrap())
        })
    }

    #[test]
    fn a_store_that_comes_later_gets_a_search_of_its_own() {
        // The program opens the file after the first search looked at it.
        let (scan, count, door) = blocked(LONG, |number, show| {
            if number == 1 {
                show(open_file("second"));
            }
        });
        assert_eq!(
            two_stores(&scan, &door),
            [vec![], vec![open_file("second")]]
        );
        assert_eq!(walks(&count), 2);
    }

    #[test]
    fn a_store_that_comes_later_uses_what_the_rest_of_the_search_finds() {
        let (scan, count, door) = blocked(LONG, |_, show| show(open_file("second")));
        assert_eq!(
            two_stores(&scan, &door),
            [vec![], vec![open_file("second")]]
        );
        assert!(state(&scan).current.as_ref().unwrap().is_done);
        assert_eq!(walks(&count), 1);
    }

    #[test]
    fn a_program_counts_also_if_the_search_hangs_or_fails_after_it() {
        let (door, opened) = channel::<()>();
        let opened = Mutex::new(opened);
        let hangs = move |show: &mut dyn FnMut(OpenFile)| {
            show(open_file("log"));
            lock(&opened).recv().ok();
            Ok(())
        };
        let fails = |show: &mut dyn FnMut(OpenFile)| {
            show(open_file("log"));
            Err("a later file failed".to_owned())
        };
        for scan in [
            Scan::with(hangs, SHORT, thread),
            Scan::with(fails, LONG, thread),
        ] {
            assert_eq!(ask(&scan, "log"), Ok(vec![open_file("log")]));
        }
        assert_eq!(
            ask(&Scan::with(fails, LONG, thread), "other"),
            Err("a later file failed".to_owned())
        );
        drop(door);
    }

    #[test]
    fn a_look_at_the_path_that_hangs_does_not_stop_the_store() {
        let (door, opened) = channel::<()>();
        let opened = Mutex::new(opened);
        let walk = |show: &mut dyn FnMut(OpenFile)| {
            show(open_file("log"));
            Ok(())
        };
        let scan = Scan::with(walk, SHORT, thread);
        let watched = Watched::from([("log".to_owned(), "log".into())]);
        let found = scan.holders(Path::new("state.db"), watched, move |_, _| {
            lock(&opened).recv().is_err()
        });
        assert_eq!(found, Ok(vec![]));
        drop(door);
    }

    #[test]
    fn a_search_that_cannot_begin_does_not_stop_later_ones() {
        let starts = AtomicUsize::new(0);
        let scan = Scan::with(
            |_: &mut dyn FnMut(OpenFile)| Ok(()),
            LONG,
            move |work| match starts.fetch_add(1, Ordering::SeqCst) {
                0 => Err(io::Error::other("no thread")),
                _ => thread(work),
            },
        );
        assert_eq!(ask(&scan, "log"), Err("no thread".to_owned()));
        assert_eq!(ask(&scan, "log"), Ok(vec![]));
    }

    #[test]
    fn only_a_search_that_used_all_its_time_is_late() {
        let scan = Scan::with(|_: &mut dyn FnMut(OpenFile)| Ok(()), LONG, thread);
        let long_ago = Instant::now().checked_sub(LONG).unwrap();
        for (started, is_late) in [(Instant::now(), false), (long_ago, true)] {
            let (done, verdict) = channel();
            let request = Arc::new(Request {
                watched: Watched::new(),
                judge: Box::new(|_, _| false),
                found: Mutex::default(),
                done,
            });
            *state(&scan) = State {
                current: Some(Pass {
                    started,
                    requests: vec![],
                    complete: 0,
                    is_done: false,
                    is_late: false,
                    is_skip_logged: false,
                }),
                queued: vec![request.clone()],
                next_try: None,
            };
            assert_eq!(scan.0.give_up(&request, &verdict), None);
            let state = state(&scan);
            assert!(state.queued.is_empty());
            assert_eq!(state.current.as_ref().unwrap().is_late, is_late);
            // Later stores do not search for a moment, also if the search ends now.
            let is_paused = state.next_try.is_some_and(|next| next > Instant::now());
            assert_eq!(is_paused, is_late);
        }
    }
}
