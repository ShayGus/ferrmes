//! The runs that this connection of the API server knows: the state of each one and its events.
//!
//! Hermes: `_RunStream`, `_set_run_status` and the sweep in `gateway/platforms/api_server_runs.py` (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
};

use ferrmes_channels::ApiWork;
use serde_json::{Map, Value, json};
use tokio::sync::{
    OnceCell,
    mpsc::{self, error::TrySendError},
};
use tracing::debug;

use super::{
    LOG, lock,
    responses::ResponseFile,
    run_keys::{RunKeys, is_terminal},
    turns::now,
};

/// How many events of a run a late caller can still read.
const MOST_KEPT: usize = 1000;
/// How many events wait for a caller that reads slowly.
const MOST_WAITING: usize = 256;
/// How long the events of a run stay that nobody reads, in seconds (`_RUN_STREAM_TTL`).
const STREAM_TIME: f64 = 300.0;
/// How long the state of a run stays after its end, in seconds (`_RUN_STATUS_TTL`).
const STATE_TIME: f64 = 3600.0;

const INTERRUPTED: &str = "Gateway shutdown interrupted the run.";

pub(super) type Fields = Map<String, Value>;
/// An event with its number. `None`: the run ended.
pub(super) type Numbered = (i64, Option<Arc<Value>>);

/// The fields of a JSON object that the code writes itself.
pub(super) fn fields(object: Value) -> Fields {
    match object {
        Value::Object(fields) => fields,
        _ => Fields::new(),
    }
}

/// One event of a run (`_run_event`).
pub(super) fn event(run: &str, name: &str, about: Fields) -> Value {
    let mut event = json!({"event": name, "run_id": run, "timestamp": now()});
    if let Some(event) = event.as_object_mut() {
        event.extend(about);
    }
    event
}

/// The events of one run. Each caller that follows it gets them all.
#[derive(Default)]
pub(super) struct RunStream(Mutex<Stream>);

#[derive(Default)]
struct Stream {
    seats: Vec<Seat>,
    kept: VecDeque<Numbered>,
    next: i64,
    has_ended: bool,
}

struct Seat {
    events: mpsc::Sender<Numbered>,
    is_too_slow: Arc<AtomicBool>,
}

/// A caller that follows a run.
pub(super) struct Follower {
    /// What came before this caller.
    pub(super) missed: Vec<Numbered>,
    /// The run had ended before this caller came.
    pub(super) is_late: bool,
    events: mpsc::Receiver<Numbered>,
    is_too_slow: Arc<AtomicBool>,
}

impl Follower {
    /// `None`: the caller reads too slowly, so it gets nothing more.
    pub(super) async fn next(&mut self) -> Option<Numbered> {
        if self.is_too_slow.load(SeqCst) {
            return None;
        }
        self.events.recv().await
    }
}

impl RunStream {
    /// `None` ends the stream.
    fn tell(&self, event: Option<Value>) {
        let mut stream = lock(&self.0);
        if stream.has_ended {
            return;
        }
        let event = (stream.next, event.map(Arc::new));
        stream.next += 1;
        stream.has_ended = event.1.is_none();
        if stream.kept.len() == MOST_KEPT {
            stream.kept.pop_front();
        }
        stream.kept.push_back(event.clone());
        stream
            .seats
            .retain(|seat| match seat.events.try_send(event.clone()) {
                Ok(()) => true,
                Err(problem) => {
                    seat.is_too_slow
                        .store(matches!(problem, TrySendError::Full(_)), SeqCst);
                    false
                }
            });
    }

    /// Gives a caller the events after the one with the number `last`.
    pub(super) fn follow(&self, last: i64) -> Follower {
        let mut stream = lock(&self.0);
        let after = stream.kept.iter().filter(|(number, _)| *number > last);
        let missed: Vec<Numbered> = after.cloned().collect();
        let (events, waiting) = mpsc::channel(MOST_WAITING + missed.len());
        let is_too_slow = Arc::new(AtomicBool::new(false));
        stream.seats.push(Seat {
            events,
            is_too_slow: Arc::clone(&is_too_slow),
        });
        Follower {
            missed,
            is_late: stream.has_ended,
            events: waiting,
            is_too_slow,
        }
    }

    fn is_followed(&self) -> bool {
        let stream = lock(&self.0);
        stream.seats.iter().any(|seat| !seat.events.is_closed())
    }
}

/// What the connection knows about a run. Each part has its own time.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Hermes keeps these in separate tables, and more than one can be true"
)]
struct Run {
    /// Which callers may see it. It stays as long as one of the parts that it protects.
    owner: Option<String>,
    stream: Option<Arc<RunStream>>,
    stream_began: f64,
    status: Option<Fields>,
    /// The state goes to the file too, because the caller named the run.
    is_keyed: bool,
    /// A task works on it.
    is_live: bool,
    is_stopping: bool,
    was_interrupted: bool,
    /// The accepted request behind it, if the run has a name that the queue does not know.
    admission: Option<String>,
}

impl Run {
    fn is_over(&mut self) -> bool {
        let is_forgotten = self.status.is_none() && !self.is_live && self.stream.is_none();
        if is_forgotten {
            self.owner = None;
        }
        is_forgotten && !self.is_stopping && self.admission.is_none()
    }

    fn retire(&mut self) {
        self.is_live = false;
        self.is_stopping = false;
        self.was_interrupted = false;
    }

    /// Returns whether the file has to get the new state.
    fn set_status(
        &mut self,
        id: &str,
        status: &str,
        mut about: Fields,
        stop_began: Option<f64>,
    ) -> bool {
        const SAVED: [&str; 6] = [
            "output",
            "error",
            "usage",
            "pending_steer",
            "session_id",
            "shutdown_requested_at",
        ];
        let now = Value::from(now());
        let says_much = about.keys().any(|name| SAVED.contains(&name.as_str()));
        let current = self.status.get_or_insert_default();
        let is_new = current.get("status").and_then(Value::as_str) != Some(status);
        current.insert("object".to_owned(), "hermes.run".into());
        current.insert("run_id".to_owned(), id.into());
        current.insert("status".to_owned(), status.into());
        current.insert("updated_at".to_owned(), now.clone());
        let created = about.shift_remove("created_at").unwrap_or(now);
        current.entry("created_at").or_insert(created);
        current.extend(about);
        let is_over = is_terminal(current);
        if let Some(stop_began) = stop_began.filter(|_| !is_over) {
            current
                .entry("shutdown_requested_at")
                .or_insert(stop_began.into());
        }
        if status != "waiting_for_approval" {
            current.shift_remove("approval");
        }
        self.is_keyed && (is_new || is_over || says_much)
    }
}

/// The runs of one connection. A new connection begins without them, and then `state.db` has what is left.
#[derive(Default)]
pub(super) struct Runs {
    known: Mutex<HashMap<String, Run>>,
    /// When the gateway began to stop.
    stop_began: Mutex<Option<f64>>,
    pub(super) keys: OnceCell<Arc<RunKeys>>,
    pub(super) responses: ResponseFile,
    pub(super) has_sweeper: AtomicBool,
}

impl Runs {
    fn change<T>(&self, id: &str, change: impl FnOnce(&mut Run) -> T) -> T {
        let mut known = lock(&self.known);
        let run = known.entry(id.to_owned()).or_default();
        let changed = change(run);
        if run.is_over() {
            known.remove(id);
        }
        changed
    }

    fn look<T>(&self, id: &str, look: impl FnOnce(&Run) -> Option<T>) -> Option<T> {
        lock(&self.known).get(id).and_then(look)
    }

    /// A new run with its stream. Returns its first state.
    pub(super) fn add(&self, id: &str, owner: &str, session: &str, model: &Value) -> Fields {
        let began = now();
        let about = fields(json!({"created_at": began, "session_id": session, "model": model}));
        let stop_began = *lock(&self.stop_began);
        self.change(id, |run| {
            run.owner = Some(owner.to_owned());
            run.stream = Some(Arc::default());
            run.stream_began = began;
            run.set_status(id, "queued", about, stop_began);
            run.status.clone().unwrap_or_default()
        })
    }

    pub(super) fn forget(&self, id: &str) {
        lock(&self.known).remove(id);
    }

    /// The file has this run too.
    pub(super) fn set_keyed(&self, id: &str) {
        self.change(id, |run| run.is_keyed = true);
    }

    /// Keeps the state of a run that the file had.
    pub(super) fn put_back(&self, id: &str, owner: &str, status: &Fields) {
        self.change(id, |run| {
            run.status = Some(status.clone());
            run.is_keyed = true;
            run.owner = Some(owner.to_owned());
        });
    }

    /// A request whose steps go only to its own caller. It is a run too, so that the caller can answer its questions.
    pub(super) fn add_request(&self, id: &str, owner: &str, status: &str, about: Fields) {
        let stop_began = *lock(&self.stop_began);
        self.change(id, |run| {
            run.owner = Some(owner.to_owned());
            run.set_status(id, status, about, stop_began);
        });
    }

    /// The accepted request behind a run, as long as it is open.
    pub(super) fn name_admission(&self, id: &str, admission: Option<String>) {
        self.change(id, |run| run.admission = admission);
    }

    pub(super) fn admission_of(&self, id: &str) -> Option<String> {
        self.look(id, |run| run.admission.clone())
    }

    pub(super) fn owner_of(&self, id: &str) -> Option<String> {
        self.look(id, |run| run.owner.clone())
    }

    pub(super) fn status_of(&self, id: &str) -> Option<Fields> {
        self.look(id, |run| run.status.clone())
    }

    pub(super) fn stream_of(&self, id: &str) -> Option<Arc<RunStream>> {
        self.look(id, |run| run.stream.clone())
    }

    pub(super) fn is_live(&self, id: &str) -> bool {
        self.look(id, |run| Some(run.is_live)) == Some(true)
    }

    pub(super) fn is_stopping(&self, id: &str) -> bool {
        self.look(id, |run| Some(run.is_stopping)) == Some(true)
    }

    pub(super) fn was_interrupted(&self, id: &str) -> bool {
        self.look(id, |run| Some(run.was_interrupted)) == Some(true)
    }

    pub(super) fn set_stopping(&self, id: &str) {
        self.change(id, |run| run.is_stopping = true);
    }

    /// No part of the run outlives its caller.
    pub(super) fn forget_stop(&self, id: &str) {
        self.change(id, |run| run.is_stopping = false);
    }

    /// Returns whether the file has to get the new state.
    pub(super) fn set_status(&self, id: &str, status: &str, about: Fields) -> bool {
        let stop_began = *lock(&self.stop_began);
        self.change(id, |run| run.set_status(id, status, about, stop_began))
    }

    /// An event that the state of the run also names. The rest of the state stays.
    pub(super) fn show(&self, id: &str, name: &str, about: Fields) {
        let status = self.status_of(id);
        let status = status
            .as_ref()
            .and_then(|status| status.get("status")?.as_str());
        let last = fields(json!({"last_event": name}));
        self.set_status(id, status.unwrap_or("running"), last);
        self.tell(id, name, about);
    }

    /// An event for the callers that follow the run.
    pub(super) fn tell(&self, id: &str, name: &str, about: Fields) {
        if let Some(stream) = self.stream_of(id) {
            stream.tell(Some(event(id, name, about)));
        }
    }

    /// A task begins to work on the run. The mark goes away with what this returns.
    pub(super) fn begin(self: &Arc<Self>, id: &str) -> Live {
        self.change(id, |run| run.is_live = true);
        Live {
            runs: Arc::clone(self),
            stream: self.stream_of(id),
            id: id.to_owned(),
        }
    }

    pub(super) fn work(&self) -> ApiWork {
        let known = lock(&self.known);
        let is_open = |run: &&Run| {
            let status = run.status.as_ref().and_then(|status| status.get("status"));
            matches!(
                status.and_then(Value::as_str),
                Some("queued" | "running" | "waiting_for_approval" | "stopping")
            )
        };
        ApiWork {
            structured_runs: known.values().filter(is_open).count(),
            live_run_tasks: known.values().filter(|run| run.is_live).count(),
            stored_runs: known.values().filter(|run| run.status.is_some()).count(),
            ..ApiWork::default()
        }
    }

    /// Marks each open run, because the gateway stops (`_mark_shutdown_requested`). Returns those whose state goes to
    /// the file.
    pub(super) fn mark_stop(&self) -> Vec<String> {
        let began = *lock(&self.stop_began).get_or_insert_with(now);
        let mut known = lock(&self.known);
        let mut saved = Vec::new();
        for (id, run) in &mut *known {
            let Some(status) = &run.status else {
                continue;
            };
            if is_terminal(status) || status.contains_key("shutdown_requested_at") {
                continue;
            }
            let name = status.get("status").and_then(Value::as_str);
            let name = name.filter(|name| !name.is_empty()).unwrap_or("running");
            let (name, about) = (name.to_owned(), json!({"shutdown_requested_at": began}));
            if run.set_status(id, &name, fields(about), Some(began)) {
                saved.push(id.clone());
            }
        }
        saved
    }

    /// The gateway ends the runs that still work (`_mark_shutdown_interrupted_runs`). Returns those whose state goes to
    /// the file.
    pub(super) fn interrupt(&self) -> Vec<String> {
        let stop_began = *lock(&self.stop_began);
        let mut known = lock(&self.known);
        let mut saved = Vec::new();
        for (id, run) in known.iter_mut().filter(|(_, run)| run.is_live) {
            run.was_interrupted = true;
            let about = json!({"error": INTERRUPTED, "last_event": "run.interrupted"});
            if run.set_status(id, "interrupted", fields(about), stop_began) {
                saved.push(id.clone());
            }
        }
        saved
    }

    /// How a run ends that the gateway interrupted.
    pub(super) fn interruption() -> Fields {
        fields(json!({"error": INTERRUPTED}))
    }

    /// Forgets old events and the states of old runs (`_sweep_orphaned_runs_once`).
    pub(super) fn sweep(&self, now: f64) {
        lock(&self.known).retain(|id, run| {
            if let Some(stream) = &run.stream
                && now - run.stream_began > STREAM_TIME
                && !stream.is_followed()
            {
                debug!(target: LOG, "[api_server] sweeping expired run transport {id}");
                run.stream = None;
                if !run.is_live {
                    run.retire();
                }
            }
            let is_old = run.status.as_ref().is_some_and(|status| {
                let name = status.get("status").and_then(Value::as_str);
                let changed = status.get("updated_at").and_then(Value::as_f64);
                matches!(name, Some("completed" | "failed" | "cancelled"))
                    && now - changed.unwrap_or_default() > STATE_TIME
            });
            if is_old {
                run.status = None;
                run.is_keyed = false;
            }
            !run.is_over()
        });
    }
}

/// A run that a task works on.
pub(super) struct Live {
    runs: Arc<Runs>,
    stream: Option<Arc<RunStream>>,
    id: String,
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(stream) = &self.stream {
            stream.tell(None);
        }
        self.runs.change(&self.id, Run::retire);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: &str = "scope";

    fn runs() -> Arc<Runs> {
        let runs = Arc::new(Runs::default());
        runs.add("run_1", SCOPE, "chat", &"model".into());
        runs
    }

    fn numbers(events: &[Numbered]) -> Vec<i64> {
        events.iter().map(|(number, _)| *number).collect()
    }

    #[tokio::test]
    async fn a_late_caller_gets_the_last_thousand_events() {
        let runs = runs();
        for _ in 0..1005 {
            runs.tell("run_1", "message.delta", Fields::new());
        }
        let stream = runs.stream_of("run_1").unwrap();
        let all = stream.follow(-1);
        assert_eq!(all.missed.len(), 1000);
        assert_eq!(all.missed[0].0, 5);
        assert_eq!(numbers(&stream.follow(1002).missed), [1003, 1004]);
        assert!(!all.is_late);
        drop(runs.begin("run_1"));
        let late = stream.follow(1005);
        assert!(late.missed.is_empty() && late.is_late);
    }

    #[tokio::test]
    async fn a_slow_caller_gets_nothing_more() {
        let runs = runs();
        let stream = runs.stream_of("run_1").unwrap();
        let (mut slow, mut fast) = (stream.follow(-1), stream.follow(-1));
        for number in 0..=256 {
            runs.tell("run_1", "message.delta", Fields::new());
            assert_eq!(fast.next().await.unwrap().0, number);
        }
        assert!(slow.next().await.is_none());
        runs.tell("run_1", "message.delta", Fields::new());
        assert_eq!(fast.next().await.unwrap().0, 257);
    }

    #[test]
    fn the_sweep_keeps_what_somebody_still_needs() {
        let runs = runs();
        let live = runs.begin("run_1");
        let later = now() + 301.0;
        let follower = runs.stream_of("run_1").unwrap().follow(-1);
        runs.sweep(later);
        assert!(runs.stream_of("run_1").is_some());
        drop(follower);
        runs.sweep(later);
        assert!(runs.stream_of("run_1").is_none());
        assert!(runs.is_live("run_1"));
        drop(live);
        runs.set_status("run_1", "completed", Fields::new());
        runs.sweep(now() + 3599.0);
        assert_eq!(runs.owner_of("run_1").as_deref(), Some(SCOPE));
        runs.sweep(now() + 3601.0);
        assert!(lock(&runs.known).is_empty());
    }

    #[test]
    fn the_file_gets_only_changes_that_count() {
        let runs = runs();
        runs.set_keyed("run_1");
        assert!(runs.set_status("run_1", "running", Fields::new()));
        let last = fields(json!({"last_event": "tool.started"}));
        assert!(!runs.set_status("run_1", "running", last));
        assert!(runs.set_status("run_1", "running", fields(json!({"usage": {}}))));
        assert_eq!(runs.mark_stop(), ["run_1"]);
        assert_eq!(runs.mark_stop().len(), 0);
        let _live = runs.begin("run_1");
        assert_eq!(runs.interrupt(), ["run_1"]);
        let status = runs.status_of("run_1").unwrap();
        assert_eq!(status["status"], "interrupted");
        assert_eq!(status["error"], INTERRUPTED);
        assert!(runs.was_interrupted("run_1"));
    }
}
