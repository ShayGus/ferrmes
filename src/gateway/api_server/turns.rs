//! The turns that requests of the API server start. Each request waits in the durable queue of its chat in `state.db`, so
//! it runs once, also when ferrmes stops before.
//!
//! Hermes: `gateway/session_api_turn.py` and `gateway/session_api.py` (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ferrmes_channels::{ApiWork, Platform, SessionSource};
use ferrmes_redact::Options;
use ferrmes_storage::{
    API_PRINCIPAL, AdmissionError, AdmissionIntent, AdmissionRow, AdmissionStatus, ApiTarget,
    ClaimOutcome, ExpectedHead, NewAdmission, NewApiBinding, SettleAdmission, TurnOutcome,
    str_repr,
};
use ferrmes_tools::json_fmt::json_to_value;
use ferrmes_types::{Json, JsonObject, SessionId as SavedId, StoredMessage, Wtf8};
use regex::Regex;
use serde_json::{Map, Value, json};
use tokio::{
    sync::{oneshot, watch},
    time::{MissedTickBehavior, interval, timeout},
};
use tracing::{debug, error, info, warn};

use super::{
    Api, Door,
    entry::{Begun, Entry},
    lock,
};
use crate::gateway::{
    Gateway,
    active_sessions::Claim,
    agent::Start,
    chat_apps::{self, MOST_FOLLOWING},
    config::Route,
    ids::{SessionId, SubmissionId, random_hex},
    is_python_truthy,
    outbox::Outbox,
    session::{
        About, ApiTurn, BreaksOff, ChatApp, ClaimPauses, EndOfTurn, EndPauses, Late,
        MessageOptions, NewMessage, Observed, Observer, Observers, Part, QuestionFrom, Request,
        Session, TurnAdmission, Wants, scope_in,
    },
    storage::{StorageError, passes},
    text::{WireText, pattern},
    turn::NO_MODEL_WITHOUT_PLACE,
};

const LOG: &str = "gateway.session_api_turn";
const RUN: &str = "gateway.run";
/// How many chats of programs stay open between their turns.
const MOST_OPEN: usize = 128;
const BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// What a caller reads when its input waits for the next start of ferrmes.
const QUEUED: &str = "ferrmes is restarting. Your input is saved and will run once when it is back; do not resend it.";

/// Why a request starts no turn, or why its result is not known.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum ApiRefusal {
    /// The input waits. The next gateway runs it once.
    #[error("{QUEUED}")]
    Queued,
    /// A reason of the durable queue, such as `admission_conflict`.
    #[error("{0}")]
    Reason(String),
    /// `state.db` does not work. Some routes show the error of it, and the others only `storage_unavailable`.
    #[error("{text}")]
    Store {
        /// The name of the error in Hermes.
        name: &'static str,
        text: String,
        /// The same text for the log.
        log: String,
    },
}

impl ApiRefusal {
    pub(super) const DRAINING: &str = "runtime_draining";
    pub(super) const UNKNOWN: &str = "unknown_execution";
    const CONFLICT: &str = "admission_conflict";

    pub(super) fn because(reason: &str) -> Self {
        Self::Reason(reason.to_owned())
    }

    pub(super) fn reason(&self) -> &str {
        match self {
            Self::Queued => "admission_queued",
            Self::Reason(reason) => reason,
            Self::Store { .. } => "storage_unavailable",
        }
    }

    /// The name of the exception in Hermes.
    pub(super) const fn name(&self) -> &'static str {
        match self {
            Self::Queued => "AdmissionQueued",
            Self::Reason(_) => "AuthorityRefusal",
            Self::Store { name, .. } => name,
        }
    }

    pub(super) fn log_message(&self) -> String {
        match self {
            Self::Store { log, .. } => log.clone(),
            // The log has the text of Hermes.
            Self::Queued => QUEUED.replacen("ferrmes", "Hermes", 1),
            Self::Reason(reason) => reason.clone(),
        }
    }

    /// The error as Python writes it, and whether the disk is full, if the file can take the change later.
    fn of_a_busy_file(&self) -> Option<(String, bool)> {
        match self {
            Self::Store { name, log, .. } if passes(name) => Some((
                format!("{name}({})", str_repr(log.as_str())),
                *name == "DiskFull",
            )),
            _ => None,
        }
    }

    /// Where Hermes refuses a request of the queue, for the log.
    fn check(&self) -> &'static str {
        match self.reason() {
            Self::DRAINING => " at _require_admission_open:338",
            Self::UNKNOWN => " at _claim_next:1554",
            "permission_denied" => " at check_api_settings:97",
            _ => "",
        }
    }
}

impl From<AdmissionError> for ApiRefusal {
    fn from(problem: AdmissionError) -> Self {
        match problem {
            AdmissionError::Store(problem) => StorageError::from(problem).into(),
            refusal => Self::Reason(refusal.to_string()),
        }
    }
}

impl From<StorageError> for ApiRefusal {
    fn from(problem: StorageError) -> Self {
        Self::Store {
            name: problem.exception().unwrap_or("PersistenceError"),
            text: problem.to_string(),
            log: problem.log_message(),
        }
    }
}

/// One turn that a request asks for.
#[derive(Clone, Debug, Default)]
pub(super) struct NewTurn {
    /// The chat. `None`: a new one.
    pub(super) session: Option<String>,
    /// The name that the caller gives to its conversation, if it gave no chat.
    pub(super) declared_key: Option<String>,
    /// The same name, also when the caller gave a chat.
    pub(super) caller_key: Option<String>,
    /// The chat before the next generation that this request goes on in.
    pub(super) walked_from: Option<String>,
    pub(super) text: Value,
    /// The chat before the question. `None`: the saved one.
    pub(super) history: Option<Vec<Value>>,
    pub(super) settings: TurnSettings,
    /// Which callers may see the run.
    pub(super) owner_scope: Option<String>,
    pub(super) author: Option<Value>,
    /// The chat ends with this question already.
    pub(super) answers_the_last_question: bool,
    /// Somebody can answer the questions of the turn at each time.
    pub(super) is_always_answerable: bool,
    pub(super) relay_metadata: Option<Value>,
    /// The name that the caller gave to the request. The same request again gets the same turn.
    pub(super) request_key: Option<String>,
    /// The id of the run, which also names the request.
    pub(super) run_id: Option<String>,
    /// Why `state.db` cannot look up `session`.
    pub(super) unsaved_session: Option<String>,
    /// Why `state.db` does not take `request_key`.
    pub(super) unsaved_key: Option<String>,
}

/// What the request says about the turn beside the message. Hermes: `_SETTING_KEYS`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct TurnSettings {
    /// A text, or another value that is not null. Hermes takes each one.
    pub(super) system_prompt: Option<Value>,
    pub(super) requested_model: Option<String>,
    pub(super) requested_provider: Option<String>,
    pub(super) model_options: Option<Value>,
    /// The model that the settings have behind the name of the request.
    pub(super) route: Option<Map<String, Value>>,
    pub(super) session_model: Option<String>,
    /// The chat has a fixed model. No other one may answer.
    pub(super) has_fixed_model: bool,
    pub(super) requested_runtime: Option<Value>,
    pub(super) route_source: Option<String>,
    pub(super) history_delivery: Option<String>,
}

impl TurnSettings {
    fn to_json(&self) -> Value {
        json!({
            "ephemeral_system_prompt": self.system_prompt,
            "requested_model": self.requested_model,
            "requested_provider": self.requested_provider,
            "model_options": self.model_options,
            "route": self.route,
            "session_model": self.session_model,
            // A run never has a fixed model, and Hermes saves no answer for it.
            "confirmed_runtime_lock": self.route_source.is_some().then_some(self.has_fixed_model),
            "requested_runtime": self.requested_runtime,
            "route_source": self.route_source,
            "room_dispatch": null,
            "room_execution_policy": null,
            "session_history_delivery": self.history_delivery,
        })
    }

    /// `None`: a turn of a room, which ferrmes does not have.
    fn of(saved: &Map<String, Value>) -> Option<Self> {
        const KEYS: [&str; 12] = [
            "ephemeral_system_prompt",
            "requested_model",
            "requested_provider",
            "model_options",
            "route",
            "session_model",
            "confirmed_runtime_lock",
            "requested_runtime",
            "route_source",
            "room_dispatch",
            "room_execution_policy",
            "session_history_delivery",
        ];
        let is_set = |name: &str| saved.get(name).is_some_and(|value| !value.is_null());
        if saved.keys().any(|key| !KEYS.contains(&key.as_str()))
            || is_set("room_dispatch")
            || is_set("room_execution_policy")
        {
            return None;
        }
        let text = |name: &str| saved.get(name)?.as_str().map(str::to_owned);
        let value = |name: &str| saved.get(name).filter(|value| !value.is_null()).cloned();
        Some(Self {
            system_prompt: value("ephemeral_system_prompt"),
            requested_model: text("requested_model"),
            requested_provider: text("requested_provider"),
            model_options: value("model_options"),
            route: saved.get("route").and_then(Value::as_object).cloned(),
            session_model: text("session_model"),
            has_fixed_model: saved.get("confirmed_runtime_lock") == Some(&Value::Bool(true)),
            requested_runtime: value("requested_runtime"),
            route_source: text("route_source"),
            history_delivery: text("session_history_delivery"),
        })
    }
}

/// The turns of the API server that this gateway knows. They outlive the connection of the server.
#[derive(Default)]
pub(in crate::gateway) struct ApiTurns {
    /// The connection of now.
    current: Mutex<Weak<Door>>,
    /// The requests that somebody waits for, by their admission.
    watched: Mutex<HashMap<String, Watched>>,
    /// The chats whose queue a task works on. `true`: look again before the end.
    workers: Mutex<HashMap<String, bool>>,
    /// One admission at a time, so a chat does not get two at once.
    admitting: tokio::sync::Mutex<()>,
    /// The last model that a request had (`_last_resolved_model`).
    pub(super) last_model: Mutex<String>,
    /// The chats that are open, the oldest first.
    open: Mutex<VecDeque<SessionId>>,
    /// The chats whose place went to a new chat after too many stops, until the next start.
    left: Mutex<HashSet<SavedId>>,
    /// The ends of turns that the file did not take, by their admission, until a person takes note of them.
    unsaved: Mutex<HashMap<String, Unsaved>>,
    /// Requests that are accepted, but have no turn yet.
    pub(super) pending: AtomicUsize,
}

/// A request that somebody waits for, or whose turn runs.
struct Watched {
    /// The chat of the request.
    chat: String,
    observers: Arc<Observers>,
    end: watch::Sender<Option<Result<(), ApiRefusal>>>,
    /// How many wait.
    waiting: usize,
    /// A caller that comes late sees the rest of the turn, also when nobody waited before.
    is_running: bool,
}

/// Keeps the observers of a turn while it runs.
struct Kept<'a> {
    turns: &'a ApiTurns,
    admission: &'a str,
}

impl Drop for Kept<'_> {
    fn drop(&mut self) {
        self.turns
            .leave(self.admission, |watched| watched.is_running = false);
    }
}

/// An accepted request.
#[derive(Clone, Debug)]
pub(super) struct Admitted {
    pub(super) session: SavedId,
    pub(super) row: AdmissionRow,
}

/// How a turn ended.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ApiResult {
    pub(super) result: Map<String, Value>,
    pub(super) usage: Map<String, Value>,
}

impl ApiResult {
    pub(super) fn of(saved: &Json) -> Self {
        let mut saved = json_to_value(saved);
        let mut take = |name: &str| match saved[name].take() {
            Value::Object(fields) => fields,
            _ => Map::new(),
        };
        Self {
            result: take("result"),
            usage: take("usage"),
        }
    }

    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.result.get(name)?.as_str()
    }

    /// What the turn used, for the numbers of the server.
    pub(super) fn total_tokens(&self) -> u64 {
        let total = self.usage.get("total_tokens");
        total.and_then(Value::as_u64).unwrap_or(0)
    }

    pub(super) fn response(&self) -> &str {
        self.text("final_response").unwrap_or_default()
    }
}

/// What a watched request shows next.
#[derive(Debug)]
pub(super) enum Seen {
    Step(Observed),
    End(Result<ApiResult, ApiRefusal>),
}

/// A caller that waits for its turn. Who drops it goes away, and the turn goes on.
pub(super) struct Watching {
    api: Arc<Api>,
    pub(super) admitted: Admitted,
    observer: Option<Observer>,
    end: watch::Receiver<Option<Result<(), ApiRefusal>>>,
    /// The turn ended before somebody watched it.
    is_settled: bool,
    /// The questions that came before this caller.
    missed: VecDeque<Value>,
    /// The names of the questions that the caller got.
    asked: HashSet<String>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.observer = None;
        let id = &self.admitted.row.admission_id;
        self.api
            .turns()
            .leave(id, |one| one.waiting = one.waiting.saturating_sub(1));
    }
}

impl Watching {
    /// Whether another caller waits for the same turn.
    pub(super) fn is_shared(&self) -> bool {
        lock(&self.api.turns().watched)
            .get(&self.admitted.row.admission_id)
            .is_some_and(|one| one.waiting > 1)
    }

    /// The next step of the turn, then its end. A question comes once.
    pub(super) async fn next(&mut self) -> Seen {
        loop {
            let seen = self.next_of_all().await;
            if let Seen::Step(Observed::Question { kind, payload }) = &seen
                && kind.ends_with(".request")
                && let Some(id) = payload["prompt_id"].as_str()
                && !self.asked.insert(id.to_owned())
            {
                continue;
            }
            return seen;
        }
    }

    async fn next_of_all(&mut self) -> Seen {
        if let Some(payload) = self.missed.pop_front() {
            let kind = if payload["kind"] == "clarify" {
                "clarify.request"
            } else {
                "approval.request"
            };
            return Seen::Step(Observed::Question { kind, payload });
        }
        if std::mem::take(&mut self.is_settled) {
            let result = self.api.settled(&self.admitted.row.admission_id).await;
            if let (Ok(result), Some(observer)) = (&result, &mut self.observer) {
                observer.steps.close();
                self.observer = None;
                return Seen::Step(Observed::Text(result.response().to_owned()));
            }
            return Seen::End(result);
        }
        loop {
            let Some(observer) = &mut self.observer else {
                return Seen::End(self.api.settled(&self.admitted.row.admission_id).await);
            };
            if let Ok(step) = observer.steps.try_recv() {
                return Seen::Step(step);
            }
            let ended = self.end.borrow_and_update().clone();
            if let Some(ended) = ended {
                // A step can come between the look above and this one.
                if let Ok(step) = observer.steps.try_recv() {
                    return Seen::Step(step);
                }
                self.observer = None;
                if let Err(refusal) = ended {
                    return Seen::End(Err(self.at_the_stop(refusal).await));
                }
                continue;
            }
            tokio::select! {
                biased;
                Some(step) = observer.steps.recv() => return Seen::Step(step),
                _ = self.end.changed() => {}
            }
        }
    }

    /// A request that still waits when the gateway stops runs in the next one. Its caller has to know that.
    async fn at_the_stop(&self, refusal: ApiRefusal) -> ApiRefusal {
        if refusal.reason() != ApiRefusal::DRAINING {
            return refusal;
        }
        let id = self.admitted.row.admission_id.clone();
        let storage = &self.api.gateway.storage;
        let row = storage.read(move |db| db.get_session_admission(&id)).await;
        match row {
            Ok(Some(row)) if row.status == AdmissionStatus::Queued => ApiRefusal::Queued,
            _ => refusal,
        }
    }

    /// Waits for the end without a look at the steps.
    pub(super) async fn end(mut self) -> Result<ApiResult, ApiRefusal> {
        loop {
            if let Seen::End(end) = self.next().await {
                return end;
            }
        }
    }
}

pub(super) fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

impl ApiTurns {
    /// Ends each wait, because the gateway stops. A turn that runs has ended before.
    pub(in crate::gateway) fn close(&self) {
        self.release(|_| true, &ApiRefusal::because(ApiRefusal::DRAINING));
    }

    /// Ends each wait for these requests, because no turn answers them now. Hermes: `_pause` in
    /// `gateway/session_authority.py`.
    fn release(&self, is_meant: impl Fn(&Watched) -> bool, refusal: &ApiRefusal) {
        let watched = lock(&self.watched);
        for one in watched.values().filter(|one| is_meant(one)) {
            one.end.send_if_modified(|end| {
                let is_open = end.is_none();
                if is_open {
                    *end = Some(Err(refusal.clone()));
                }
                is_open
            });
        }
    }

    fn release_chat(&self, chat: &SavedId, refusal: &ApiRefusal) {
        self.release(|one| one.chat == chat.as_str(), refusal);
    }

    pub(super) fn end(&self, admission: &str, end: Result<(), ApiRefusal>) {
        if let Some(watched) = lock(&self.watched).get(admission) {
            watched.end.send_replace(Some(end));
        }
    }

    /// A new chat has the place of this one, because too many stops in a row cut off its turns. As in Hermes, a request
    /// for the old chat takes the place back, but gets no model until the next start of the gateway.
    pub(super) fn leave_place(&self, chat: &SavedId) {
        lock(&self.left).insert(chat.clone());
    }

    fn has_left(&self, chat: &SavedId) -> bool {
        lock(&self.left).contains(chat)
    }

    pub(super) fn unsaved(&self, admission: &str) -> Option<Unsaved> {
        lock(&self.unsaved).get(admission).cloned()
    }

    pub(super) fn forget_unsaved(&self, admission: &str) {
        lock(&self.unsaved).remove(admission);
    }

    /// Changes what is known about the watchers of a request.
    fn with<T>(&self, row: &AdmissionRow, work: impl FnOnce(&mut Watched) -> T) -> T {
        let mut watched = lock(&self.watched);
        let one = watched.entry(row.admission_id.clone());
        work(one.or_insert_with(|| {
            let data = row.payload.get("api_turn_v1");
            let mark = data.and_then(|data| data.get("durable_approvals"));
            Watched {
                chat: row.target_session_id.clone(),
                observers: Observers::new(mark.is_some()),
                end: watch::Sender::new(None),
                waiting: 0,
                is_running: false,
            }
        }))
    }

    /// The same when a caller or the turn goes away. The last one takes the rest with it.
    fn leave(&self, admission: &str, change: impl FnOnce(&mut Watched)) {
        let mut watched = lock(&self.watched);
        if let Some(one) = watched.get_mut(admission) {
            change(one);
            if one.waiting == 0 && !one.is_running {
                watched.remove(admission);
            }
        }
    }

    fn keep<'a>(&'a self, row: &'a AdmissionRow) -> Kept<'a> {
        self.with(row, |one| one.is_running = true);
        Kept {
            turns: self,
            admission: &row.admission_id,
        }
    }

    /// The turns use this connection from now on.
    pub(super) fn use_door(&self, door: &Arc<Door>) {
        *lock(&self.current) = Arc::downgrade(door);
    }

    /// The API server of now, which the turns use.
    pub(super) fn current(&self) -> Option<Arc<Api>> {
        let door = lock(&self.current).upgrade();
        door?.api()
    }

    /// Opens the files of the API server, if there is one. An error says what is wrong with a file.
    pub(in crate::gateway) async fn begin(&self) -> Result<(), String> {
        match self.current() {
            Some(api) => api.begin().await,
            None => Ok(()),
        }
    }

    /// Goes on with the requests that wait since the last run of ferrmes, because programs can connect now.
    pub(in crate::gateway) fn go_on(&self) {
        if let Some(api) = self.current() {
            tokio::spawn(async move { api.recover().await });
        }
    }

    /// Marks the runs that are open while the gateway begins to stop.
    pub(in crate::gateway) async fn mark_the_stop(&self) {
        if let Some(api) = self.current() {
            api.mark_stop_of_runs().await;
        }
    }

    /// Marks the runs that the gateway does not let end.
    pub(in crate::gateway) async fn interrupt_runs(&self) {
        if let Some(api) = self.current() {
            api.interrupt_runs().await;
        }
    }

    pub(in crate::gateway) fn work(&self) -> ApiWork {
        ApiWork {
            pending_requests: self.pending.load(SeqCst),
            ..self
                .current()
                .map_or_else(ApiWork::default, |api| api.runs.work())
        }
    }
}

/// The parts of a saved request.
struct Saved {
    text: Value,
    history: Option<Vec<Value>>,
    settings: TurnSettings,
    answers_the_last_question: bool,
}

impl Saved {
    /// Hermes: `check_api_turn`. A request from an older or a newer gateway can have parts that nobody knows.
    fn of(payload: &Json) -> Result<Self, ApiRefusal> {
        const KEYS: [&str; 9] = [
            "history",
            "settings",
            "turn_author",
            "media",
            "run_owner_scope",
            "browser_control",
            "relay_metadata",
            "resume_unanswered",
            "durable_approvals",
        ];
        let invalid = || ApiRefusal::because("invalid_params");
        let mut payload = json_to_value(payload);
        let text = payload["text"].take();
        let Value::Object(mut data) = payload["api_turn_v1"].take() else {
            return Err(invalid());
        };
        let is_marked = |data: &Map<String, Value>, name: &str| match data.get(name) {
            None => Ok(false),
            Some(Value::Bool(true)) => Ok(true),
            Some(_) => Err(invalid()),
        };
        let answers_the_last_question = is_marked(&data, "resume_unanswered")?;
        is_marked(&data, "durable_approvals")?;
        let has_scope = match data.get("run_owner_scope") {
            None => true,
            Some(scope) => scope.as_str().is_some_and(is_owner_scope),
        };
        let has_metadata = data.get("relay_metadata").is_none_or(Value::is_object);
        if data.keys().any(|key| !KEYS.contains(&key.as_str())) || !has_scope || !has_metadata {
            return Err(invalid());
        }
        let history = match data.remove("history") {
            Some(Value::Null) => None,
            Some(Value::Array(history)) => Some(history),
            _ => return Err(invalid()),
        };
        let Some(Value::Object(settings)) = data.remove("settings") else {
            return Err(invalid());
        };
        let settings =
            TurnSettings::of(&settings).ok_or_else(|| ApiRefusal::because("permission_denied"))?;
        Ok(Self {
            text,
            history,
            settings,
            answers_the_last_question,
        })
    }
}

impl Saved {
    fn has_no_text(&self) -> bool {
        let parts = self.text.as_array();
        parts.is_some_and(|parts| parts.iter().all(|part| part["type"] != "text"))
    }

    /// Where the turn of Hermes fails. Hermes looks up the speed, the roles of the messages before the question and the
    /// kinds of its parts in sets, which cannot have a list or an object, and it adds the instructions to its own text.
    /// The name of the chat goes to the programs that the agent starts, and there it cannot have a NUL.
    fn breaks_off(&self, chat: &SavedId) -> Option<BreaksOff> {
        let is_no_key = |value: &Value| value.is_array() || value.is_object();
        let mut parts = self.text.as_array().into_iter().flatten();
        let mut messages = self.history.iter().flatten();
        let options = self.settings.model_options.as_ref();
        let instructions = self.settings.system_prompt.as_ref();
        if chat.as_str().contains('\0')
            || options.is_some_and(|options| is_no_key(&options["service_tier"]))
        {
            return Some(BreaksOff::Start);
        }
        if parts.any(|part| is_no_key(&part["type"])) {
            return Some(BreaksOff::Question);
        }
        let breaks_off = messages.any(|message| is_no_key(&message["role"]))
            || instructions.is_some_and(|text| !text.is_string() && is_python_truthy(text));
        breaks_off.then_some(BreaksOff::Context)
    }
}

pub(super) fn is_owner_scope(scope: &str) -> bool {
    scope.len() == 64
        && scope
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// `_is_path_unsafe`: a name that could lead out of the folder of the chats.
pub(super) fn is_unsafe_name(name: &str) -> bool {
    static DRIVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\p{L}:"));
    name.contains("..") || name.contains(['/', '\\']) || DRIVE.is_match(name)
}

impl Api {
    pub(super) fn turns(&self) -> &ApiTurns {
        &self.gateway.api
    }

    /// The route of a chat of the API server.
    fn route_of(session: &str) -> String {
        format!("agent:main:api_server:dm:{session}")
    }

    /// Accepts a request. From here on it runs once, also after a crash. Hermes: `admit_api_steps`.
    pub(super) async fn admit(self: &Arc<Self>, turn: NewTurn) -> Result<Admitted, ApiRefusal> {
        let (api, turn) = (Arc::clone(self), turn);
        let (tell, hear) = oneshot::channel();
        tokio::spawn(async move {
            let admitted = api.admit_now(&turn).await;
            // The caller went away. Then the turn still runs, as in Hermes (`schedule_orphan`).
            if let Err(Ok(admitted)) = tell.send(admitted)
                && admitted.row.status == AdmissionStatus::Queued
            {
                api.schedule(&admitted.session);
            }
        });
        hear.await
            .unwrap_or_else(|_| Err(ApiRefusal::because("storage_unavailable")))
    }

    async fn admit_now(&self, turn: &NewTurn) -> Result<Admitted, ApiRefusal> {
        unsaved(turn.unsaved_session.as_ref())?;
        let _one = self.turns().admitting.lock().await;
        let gateway = &self.gateway;
        let wanted = match &turn.session {
            Some(id) if !id.is_empty() => id.clone(),
            _ => random_hex(),
        };
        let declared_key = turn.declared_key.clone().filter(|key| !key.is_empty());
        let named = match &declared_key {
            None => None,
            Some(key) => {
                let key = key.clone();
                let read = gateway.storage.read(move |db| db.declared_session(&key));
                read.await?
            }
        };
        let wanted = named.unwrap_or(wanted);
        let invalid = || ApiRefusal::because("invalid_params");
        let id = SavedId::new(wanted).map_err(|_| invalid())?;
        let asked = id.clone();
        let (id, existing) = gateway
            .storage
            .read(move |db| {
                let owner = db.logical_owner(&asked)?;
                let row = db.session(&owner)?;
                Ok((owner, row))
            })
            .await?;
        if gateway.drain.is_cancelled() {
            return Err(ApiRefusal::because(ApiRefusal::DRAINING));
        }
        let mut settings = turn.settings.clone();
        if let Some(route) = &mut settings.route
            && route.contains_key("api_key")
        {
            // The key stays in the settings of the server and does not go to `state.db`.
            let alias = settings.requested_model.as_deref().unwrap_or_default();
            if self.alias(alias).as_ref() != Some(route) {
                return Err(ApiRefusal::because("permission_denied"));
            }
            route.remove("api_key");
        }
        if turn
            .owner_scope
            .as_deref()
            .is_some_and(|scope| !is_owner_scope(scope))
        {
            return Err(invalid());
        }
        let is_ours = |source: &str| matches!(source, "api_server" | "bot_room");
        if existing
            .as_ref()
            .is_some_and(|row| !row.source.as_ref().is_some_and(|s| is_ours(s.as_str())))
        {
            return Err(ApiRefusal::because("permission_denied"));
        }
        let settings = settings.to_json();
        let payload = Json::from(payload(turn, &settings));
        let request = turn
            .request_key
            .clone()
            .or_else(|| turn.run_id.clone())
            .unwrap_or_else(random_hex);
        let asked = id.clone();
        let is_deleted = gateway.storage.read(move |db| db.is_retired(&asked));
        // The same request again gets its old turn, also after somebody deleted the chat.
        if !is_deleted.await? {
            self.bind(&id, declared_key.as_deref(), turn).await?;
            Saved::of(&payload)?;
        }
        unsaved(turn.unsaved_key.as_ref())?;
        let (epoch, has_client_key) = (gateway.identity.epoch.into(), turn.request_key.is_some());
        let session = id.clone();
        let admitted = gateway.storage.write(move |store| {
            Ok(store.admit_session_input(NewAdmission {
                epoch,
                principal_id: API_PRINCIPAL,
                session_id: &session,
                request_id: &request,
                payload: &payload,
                intent: AdmissionIntent::Queue,
                api: Some(ApiTarget {
                    settings: &Json::from(settings),
                    has_client_key,
                }),
            }))
        });
        let admitted = admitted.await?;
        if matches!(admitted, Err(AdmissionError::QueueFull)) {
            // A queue that nobody works on would stay full.
            self.schedule(&id);
        }
        let (row, _) = admitted?;
        Ok(Admitted { session: id, row })
    }

    /// Makes the chat one of the API server, or finds that it is one. Hermes: `bind_api_steps`.
    async fn bind(
        &self,
        id: &SavedId,
        declared_key: Option<&str>,
        turn: &NewTurn,
    ) -> Result<(), ApiRefusal> {
        let invalid = || ApiRefusal::because("invalid_params");
        if is_unsafe_name(id.as_str()) {
            return Err(invalid());
        }
        let gateway = &self.gateway;
        let route = Self::route_of(id.as_str());
        let source = source_of(id.as_str());
        let (origin, entry) =
            chat_apps::entry_of_program(&route, &source, id).ok_or_else(invalid)?;
        let mut receipt = json!({
            "profile_id": gateway.identity.profile_id,
            "session_id": id.as_str(),
            "route": route,
            "entry": entry,
        });
        if let Some(key) = declared_key {
            receipt["declared_key"] = key.into();
        }
        let Value::Object(receipt) = receipt else {
            return Err(invalid());
        };
        let (session, declared) = (id.clone(), declared_key.map(str::to_owned));
        let caller = turn.caller_key.clone().filter(|key| !key.is_empty());
        let walked = turn.walked_from.clone();
        let epoch = gateway.identity.epoch.into();
        let bound = gateway.storage.write(move |store| {
            Ok(store.bind_api(&NewApiBinding {
                epoch,
                session: &session,
                route: &route,
                origin: &Json::from(origin),
                entry: &Json::from(entry),
                receipt: &JsonObject::from(receipt),
                declared_key: declared.as_deref(),
                caller_key: caller.as_deref(),
                walked_from: walked.as_deref(),
                now: now(),
            }))
        });
        bound.await??;
        self.check_binding(id).await
    }

    /// The same before the answer begins, for a request whose chain goes on in another chat (`_bind_successor`).
    pub(super) async fn bind_ahead(&self, id: &str, turn: &NewTurn) -> Result<(), ApiRefusal> {
        let id = SavedId::new(id).map_err(|_| ApiRefusal::because("invalid_params"))?;
        self.bind(&id, None, turn).await
    }

    /// Checks an accepted request that did not end yet (`_restore_admitted`).
    pub(super) async fn check_admission(
        &self,
        session: &SavedId,
        payload: &Json,
    ) -> Result<(), ApiRefusal> {
        self.check_binding(session).await?;
        Saved::of(payload).map(drop)
    }

    /// Hermes: `restore_api_session`.
    async fn check_binding(&self, id: &SavedId) -> Result<(), ApiRefusal> {
        let asked = id.clone();
        let (receipt, row) = self
            .gateway
            .storage
            .read(move |db| Ok((db.api_binding(&asked)?, db.session(&asked)?)))
            .await?;
        let receipt = receipt.ok_or_else(|| ApiRefusal::because("not_found"))?;
        let receipt = json_to_value(&Json::from(&receipt));
        let entry = &receipt["entry"];
        if receipt["profile_id"] != *self.gateway.identity.profile_id.to_string()
            && !entry["origin"]["profile"].is_null()
        {
            return Err(ApiRefusal::because("profile_mismatch"));
        }
        let route = Self::route_of(id.as_str());
        let is_same = receipt["session_id"] == id.as_str()
            && entry["session_id"] == id.as_str()
            && entry["session_key"] == route.as_str()
            && entry["origin"]["platform"] == "api_server"
            && entry["origin"]["chat_id"] == id.as_str()
            && row.is_some_and(|row| {
                let saved = &row.details.route;
                row.source.as_ref().map(ferrmes_types::Source::as_str) == Some("api_server")
                    && saved.session_key.as_deref() == Some(&*route)
                    && saved.chat_id.as_deref() == Some(id.as_str())
                    && saved.user_id.as_deref() == entry["origin"]["user_id"].as_str()
            });
        if !is_same {
            return Err(ApiRefusal::because("admission_conflict"));
        }
        let place = Entry::of(&self.gateway, route);
        place.check(&self.gateway, id, entry).await
    }

    /// Watches an accepted request. Hermes: `observe_api_turn`.
    pub(super) async fn watch(
        self: &Arc<Self>,
        admitted: Admitted,
        wants: Wants,
    ) -> Result<Watching, ApiRefusal> {
        let id = admitted.row.admission_id.clone();
        let (observer, end) = self.turns().with(&admitted.row, |one| {
            one.waiting += 1;
            (one.observers.add(wants), one.end.subscribe())
        });
        let mut watching = Watching {
            api: Arc::clone(self),
            admitted,
            observer: Some(observer),
            end,
            is_settled: false,
            missed: VecDeque::new(),
            asked: HashSet::new(),
        };
        // The row can have changed since it was accepted. A change after this read comes to the observer.
        let wanted = id.clone();
        let read = self
            .gateway
            .storage
            .read(move |db| db.get_session_admission(&wanted));
        let current = read.await?;
        let status = current
            .as_ref()
            .map_or(watching.admitted.row.status, |row| row.status);
        match status {
            AdmissionStatus::Unknown => return Err(ApiRefusal::because(ApiRefusal::UNKNOWN)),
            AdmissionStatus::Terminal => watching.is_settled = true,
            AdmissionStatus::Queued if self.gateway.drain.is_cancelled() => {
                return Err(ApiRefusal::Queued);
            }
            AdmissionStatus::Queued => self.schedule(&watching.admitted.session),
            // A caller that comes late also gets the question that is open.
            AdmissionStatus::Started if wants == Wants::Questions => {
                watching.missed = self.open_questions(&watching.admitted.session).into();
            }
            AdmissionStatus::Started => {}
        }
        Ok(watching)
    }

    /// The questions that the turn of a chat asks now.
    pub(super) fn open_questions(&self, session: &SavedId) -> Vec<Value> {
        let name = SessionId::from(session.to_string());
        let session = self.gateway.any_session(&name);
        session.map_or_else(Vec::new, |session| session.questions_for_programs())
    }

    /// The saved result of an ended turn. Hermes: `_settled_api_result`.
    pub(super) async fn settled(&self, admission: &str) -> Result<ApiResult, ApiRefusal> {
        let id = admission.to_owned();
        let (saved, row) = self
            .gateway
            .storage
            .read(move |db| Ok((db.admission_result(&id)?, db.get_session_admission(&id)?)))
            .await?;
        if let Some(saved) = saved {
            return Ok(ApiResult::of(&saved));
        }
        let Some(row) = row else {
            return Err(ApiRefusal::because(ApiRefusal::UNKNOWN));
        };
        match row.status {
            AdmissionStatus::Queued => Err(ApiRefusal::Queued),
            _ if row.outcome.as_deref() == Some("cancelled") => {
                let result = json!({"final_response": "", "interrupted": true, "completed": false});
                let Value::Object(result) = result else {
                    return Err(ApiRefusal::because(ApiRefusal::UNKNOWN));
                };
                Ok(ApiResult {
                    result,
                    usage: Map::new(),
                })
            }
            _ => Err(ApiRefusal::because(ApiRefusal::UNKNOWN)),
        }
    }

    /// Lets a task answer what waits in the queue of a chat, if none does it already.
    pub(super) fn schedule(&self, session: &SavedId) {
        let gateway = Arc::clone(&self.gateway);
        {
            let mut workers = lock(&gateway.api.workers);
            if let Some(again) = workers.get_mut(session.as_str()) {
                *again = true;
                return;
            }
            workers.insert(session.as_str().to_owned(), false);
        }
        let session = session.clone();
        // The stop of the gateway waits for the task, so that each caller gets the end of its turn.
        let tasks = gateway.turns.clone();
        tasks.spawn(async move {
            let mut tries = Tries::default();
            loop {
                // Only what comes after the look into the queue needs another one.
                lock(&gateway.api.workers).insert(session.as_str().to_owned(), false);
                if work_on_head(&gateway, &session, &mut tries).await {
                    continue;
                }
                let mut workers = lock(&gateway.api.workers);
                if workers.get(session.as_str()) != Some(&true) {
                    workers.remove(session.as_str());
                    return;
                }
            }
        });
    }

    /// The same for a chat that a row of the queue names.
    pub(super) fn schedule_by_name(&self, session: &str) {
        if let Ok(session) = SavedId::new(session) {
            self.schedule(&session);
        }
    }

    /// Goes on with the requests that wait since the last run of ferrmes. Hermes: `recover_api_turns`.
    pub(super) async fn recover(self: &Arc<Self>) {
        if let Err(problem) = self.try_to_recover().await {
            warn!(target: LOG, "API session recovery failed: {problem}");
        }
    }

    async fn try_to_recover(&self) -> Result<(), ApiRefusal> {
        let storage = &self.gateway.storage;
        let large = storage.read(ferrmes_storage::Reader::large_api_admissions);
        let large = large.await?;
        let compacted = storage.write(move |store| store.compact_api_payloads(&large, shorten));
        compacted.await?;
        let targets = storage.read(|db| {
            let targets = db.pending_admission_targets(&[AdmissionStatus::Queued], None)?;
            let mut ours = Vec::new();
            for target in targets {
                let Ok(target) = SavedId::new(target) else {
                    continue;
                };
                let rows = db.list_session_admissions(&target, true)?;
                if rows.iter().any(|row| row.principal_id == API_PRINCIPAL) {
                    ours.push((target, rows));
                }
            }
            Ok(ours)
        });
        let mut targets = targets.await?;
        targets.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        for (session, rows) in targets {
            let mut check = self.check_binding(&session).await;
            if rows
                .iter()
                .any(|row| row.status == AdmissionStatus::Unknown)
            {
                continue;
            }
            for row in rows
                .iter()
                .filter(|row| row.status == AdmissionStatus::Queued)
            {
                check = check.and_then(|()| Saved::of(&row.payload).map(drop));
            }
            match check {
                Ok(()) => self.schedule(&session),
                Err(refusal) => {
                    let (chat, check) = (session.as_str(), refusal.check());
                    warn!(target: LOG, "API session {chat} paused: {}{check}", refusal.log_message());
                }
            }
        }
        Ok(())
    }
}

/// The refusal of `state.db` for a name of the request that has bytes that are no text.
fn unsaved(problem: Option<&String>) -> Result<(), ApiRefusal> {
    problem.map_or(Ok(()), |problem| {
        Err(ApiRefusal::Store {
            name: "UnicodeEncodeError",
            text: problem.clone(),
            log: problem.clone(),
        })
    })
}

/// The request as the queue keeps it.
fn payload(turn: &NewTurn, settings: &Value) -> Value {
    let mut data = json!({"history": turn.history, "settings": settings});
    let mut put = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            data[name] = value;
        }
    };
    put("run_owner_scope", turn.owner_scope.clone().map(Value::from));
    put("turn_author", turn.author.clone());
    // The pictures of the message. Without one the list is there too.
    put("media", turn.text.is_array().then(|| json!([])));
    put(
        "resume_unanswered",
        turn.answers_the_last_question.then(|| true.into()),
    );
    put(
        "durable_approvals",
        turn.is_always_answerable.then(|| true.into()),
    );
    put("relay_metadata", turn.relay_metadata.clone());
    json!({"text": turn.text, "api_turn_v1": data})
}

/// `AUDIO_OMITTED`
const AUDIO_OMITTED: &str = "[audio omitted: not kept after the request settled]";

/// What an ended request does not need any more: the chat that it brought, unless a later response goes on from it, and
/// the sounds. `None`: nothing changes. Hermes: `compacted_api_payload` in `session_rules/api_payloads.py`.
fn shorten(payload: &Json, request: &str) -> Option<Json> {
    let mut payload = json_to_value(payload);
    let mut has_changed = drop_sounds(&mut payload["text"]);
    let history = payload.get_mut("api_turn_v1")?.get_mut("history");
    if let Some(history @ Value::Array(_)) = history {
        if request.starts_with("responses:") {
            has_changed |= drop_sounds_of_history(history);
        } else {
            *history = Value::Null;
            has_changed = true;
        }
    }
    has_changed.then(|| payload.into())
}

/// Puts a note in place of each sound. Returns whether there was one.
fn drop_sounds(content: &mut Value) -> bool {
    let mut has_changed = false;
    for part in content.as_array_mut().into_iter().flatten() {
        if part["type"] == "input_audio" {
            *part = json!({"type": "text", "text": AUDIO_OMITTED});
            has_changed = true;
        }
    }
    has_changed
}

/// Hermes: `history_without_audio`. Returns whether something changed.
pub(super) fn drop_sounds_of_history(history: &mut Value) -> bool {
    let mut has_changed = false;
    for message in history.as_array_mut().into_iter().flatten() {
        for name in ["content", "api_content"] {
            if let Some(content) = message.get_mut(name) {
                has_changed |= drop_sounds(content);
            }
        }
    }
    has_changed
}

pub(super) fn source_of(session: &str) -> SessionSource {
    let mut source = SessionSource::new(Platform::ApiServer, session);
    source.user_id = Some("api".to_owned());
    source
}

/// What a chat remembers between two looks at its next request.
#[derive(Default)]
struct Tries {
    pauses: ClaimPauses,
    /// The request that did not fit its chat at the last look.
    conflicted: Option<String>,
}

/// The next request of a chat.
enum Head {
    Mine(Box<Claimed>),
    /// Another one is the next by now.
    Changed,
    /// There is none, or the chat is at work.
    Nothing,
}

/// A request that gets its turn now.
struct Claimed {
    api: Arc<Api>,
    row: AdmissionRow,
    saved: Saved,
    /// The newest part of the chat.
    part: SavedId,
}

/// Why the queue of a chat waits, and its next request.
struct Paused(ApiRefusal, Option<String>);

impl From<StorageError> for Paused {
    fn from(problem: StorageError) -> Self {
        Self(problem.into(), None)
    }
}

/// Takes the next request of a chat. Hermes: `_claim_next` in `gateway/session_authority.py`.
async fn claim_head(gateway: &Gateway, session: &SavedId) -> Result<Head, Paused> {
    let owner = session.clone();
    let rows = gateway
        .storage
        .read(move |db| db.list_session_admissions(&owner, true));
    let rows = rows.await?;
    let refused = |refusal: ApiRefusal| Paused(refusal, None);
    if rows
        .iter()
        .any(|row| row.status == AdmissionStatus::Unknown)
    {
        return Err(refused(ApiRefusal::because(ApiRefusal::UNKNOWN)));
    }
    let Some(head) = chat_apps::select_fifo_head(&rows) else {
        return Ok(Head::Nothing);
    };
    let Some(api) = gateway.api.current() else {
        return Ok(Head::Nothing);
    };
    let fits = api.check_binding(session).await;
    fits.map_err(|refusal| Paused(refusal, Some(head.admission_id.clone())))?;
    let saved = Saved::of(&head.payload).map_err(refused)?;
    let part = live_part(gateway, session).await?;
    if gateway.drain.is_cancelled() {
        return Err(refused(ApiRefusal::because(ApiRefusal::DRAINING)));
    }
    let epoch: i64 = gateway.identity.epoch.into();
    let (owner, expected) = (session.clone(), head.admission_id.clone());
    let claimed = gateway.storage.write(move |store| {
        Ok(store.claim_session_input(epoch, &owner, ExpectedHead::Admission(&expected)))
    });
    let claimed = claimed.await?.map_err(|refusal| refused(refusal.into()))?;
    Ok(match claimed {
        ClaimOutcome::Claimed(row) => Head::Mine(Box::new(Claimed {
            api,
            row: *row,
            saved,
            part,
        })),
        ClaimOutcome::HeadChanged => Head::Changed,
        ClaimOutcome::Empty | ClaimOutcome::Busy => Head::Nothing,
    })
}

/// Decides whether the queue of a chat goes on after this refusal. Hermes: `_claim_with_retry` in
/// `gateway/session_authority.py`.
async fn goes_on_after(
    gateway: &Gateway,
    session: &SavedId,
    Paused(refusal, head): Paused,
    tries: &mut Tries,
) -> bool {
    let turns = &gateway.api;
    if let Some((error, is_disk_full)) = refusal.of_a_busy_file() {
        if gateway.drain.is_cancelled() {
            turns.release_chat(session, &ApiRefusal::because(ApiRefusal::DRAINING));
            return false;
        }
        let pause = tries.pauses.after(session.as_str(), &error, is_disk_full);
        timeout(pause, gateway.drain.cancelled()).await.ok();
        return true;
    }
    if refusal.reason() == ApiRefusal::CONFLICT
        && let Some(head) = head
    {
        // The request that does not fit its chat two times gets no turn. The next one can fit.
        if tries.conflicted.as_ref() != Some(&head) {
            tries.conflicted = Some(head);
            return true;
        }
        if cancel(gateway, &head).await {
            turns.end(&head, Err(refusal));
            return true;
        }
    }
    warn!(
        target: "gateway.session_authority",
        "Session {} paused: {}{}", session.as_str(), refusal.log_message(), refusal.check(),
    );
    // The requests stay in the queue, for a gateway that can answer them.
    turns.release_chat(session, &refusal);
    false
}

/// Takes a request out of the queue. Returns false if it is not there any more.
async fn cancel(gateway: &Gateway, admission: &str) -> bool {
    let (epoch, id) = (gateway.identity.epoch.into(), admission.to_owned());
    let cancelled =
        gateway
            .storage
            .write(move |store| match store.cancel_session_input(epoch, &id) {
                Err(AdmissionError::Store(problem)) => Err(problem),
                other => Ok(other),
            });
    match cancelled.await {
        Ok(Ok(row)) => row.outcome.as_deref() == Some("cancelled"),
        Ok(Err(_)) => false,
        // The next look comes back to it.
        Err(_) => true,
    }
}

/// Answers the next request of a chat. Returns false if there is none, or if the chat has to wait.
async fn work_on_head(gateway: &Arc<Gateway>, session: &SavedId, tries: &mut Tries) -> bool {
    let claimed = match claim_head(gateway, session).await {
        Ok(Head::Mine(claimed)) => *claimed,
        Ok(Head::Changed) => return true,
        Ok(Head::Nothing) => return false,
        Err(paused) => return goes_on_after(gateway, session, paused, tries).await,
    };
    tries.pauses = ClaimPauses::default();
    let Claimed {
        api,
        row,
        saved,
        part,
    } = claimed;
    let turns = &gateway.api;
    let _kept = turns.keep(&row);
    let id = &row.admission_id;
    let ran = match run(&api, session, &row, saved, part).await {
        Ok(Ran::NotAtAll) => settle_as_failed(gateway, &row, "").await,
        Ok(ran) => ran,
        Err(Failed::Crash(problem)) => {
            error!(
                target: "gateway.session_authority",
                { python.details = problem },
                "Admitted turn {id} failed"
            );
            settle_as_crashed(gateway, &row).await
        }
        Err(Failed::Told(problem)) => settle_as_failed(gateway, &row, &problem).await,
    };
    if let Ran::Unsaved(end) = ran {
        if let Some(end) = end {
            lock(&turns.unsaved).insert(id.clone(), end);
        }
        match note_as_unknown(gateway, &row).await {
            Some(AdmissionStatus::Terminal) => turns.forget_unsaved(id),
            Some(_) => {
                turns.release_chat(session, &ApiRefusal::because(ApiRefusal::UNKNOWN));
                return false;
            }
            None => return false,
        }
    }
    forget_what_it_brought(gateway, id).await;
    turns.end(id, Ok(()));
    true
}

/// What a caller reads about a turn that could not start.
const FAILED: &str = "The admitted turn failed.";

/// Takes out of an ended request what nobody needs any more, see [`shorten`].
pub(super) async fn forget_what_it_brought(gateway: &Gateway, admission: &str) {
    let id = admission.to_owned();
    let shortened = gateway
        .storage
        .write(move |store| store.compact_api_payloads(&[id], shorten));
    if let Err(problem) = shortened.await {
        debug!(target: LOG, "Request {admission} keeps what it brought: {problem}");
    }
}

/// How far a turn came.
enum Ran {
    NotAtAll,
    /// The file has the end.
    Saved,
    /// The file did not take the end.
    Unsaved(Option<Unsaved>),
}

impl Ran {
    fn of(end: Option<EndOfTurn>) -> Self {
        let Some(end) = end else {
            return Self::NotAtAll;
        };
        if end.admission_settled {
            return Self::Saved;
        }
        let outcome = if end.is_failed {
            TurnOutcome::Failed
        } else if end.is_interrupted {
            TurnOutcome::Interrupted
        } else {
            TurnOutcome::Completed
        };
        Self::Unsaved(end.unsaved.map(|result| Unsaved { outcome, result }))
    }
}

/// The end of a turn that the file did not take.
#[derive(Clone)]
pub(super) struct Unsaved {
    pub(super) outcome: TurnOutcome,
    pub(super) result: Arc<Json>,
}

/// Ends a turn that did not run.
async fn settle_as_failed(gateway: &Gateway, row: &AdmissionRow, problem: &str) -> Ran {
    let problem = if problem.is_empty() { FAILED } else { problem };
    let hidden = gateway.agent.redactor().redact(problem, Options::default());
    let result = json!({
        "final_response": "", "messages": [], "failed": true, "completed": false, "error": hidden,
    });
    settle(gateway, row, result).await
}

/// The same for a turn in which Hermes breaks off. It keeps less of an end that the file did not take.
async fn settle_as_crashed(gateway: &Gateway, row: &AdmissionRow) -> Ran {
    let mut result = json!({"final_response": FAILED, "failed": true, "completed": false});
    let kept = json!({"result": result, "usage": {}});
    result["messages"] = json!([]);
    match settle(gateway, row, result).await {
        Ran::Unsaved(_) => Ran::Unsaved(Some(Unsaved {
            outcome: TurnOutcome::Failed,
            result: Arc::new(kept.into()),
        })),
        ran => ran,
    }
}

/// Hermes: `settle_with_retry` in `gateway/session_settlement_recovery.py`.
async fn settle(gateway: &Gateway, row: &AdmissionRow, mut result: Value) -> Ran {
    result["_messages_are_turn_suffix"] = true.into();
    let result = Arc::new(Json::from(json!({"result": result, "usage": {}})));
    let (epoch, generation) = (gateway.identity.epoch.into(), row.generation.unwrap_or(1));
    let mut pauses = EndPauses::of(&row.admission_id);
    let mut is_full = false;
    loop {
        let (id, saved) = (row.admission_id.clone(), Arc::clone(&result));
        let settled = gateway.storage.write(move |store| {
            let settled = store.settle_session_input(SettleAdmission {
                epoch,
                admission_id: &id,
                generation,
                outcome: TurnOutcome::Failed,
                stop_note: None,
                result: Some(&saved),
            });
            match settled {
                Err(AdmissionError::Store(problem)) => Err(problem),
                Err(refusal) => {
                    debug!(target: LOG, "Settlement of {id} skipped: {refusal}");
                    Ok(())
                }
                Ok(_) => Ok(()),
            }
        });
        let Err(problem) = settled.await else {
            return Ran::Saved;
        };
        let pause = if is_full {
            pauses.after_full_disk(&problem)
        } else {
            let pause = pauses.after(&problem);
            is_full = pause.is_none() && problem.is_disk_full();
            pause.or_else(|| is_full.then(|| pauses.on_full_disk()))
        };
        let is_over = match pause {
            Some(pause) => gateway.halt.comes_within(pause).await,
            None => true,
        };
        if is_over {
            let outcome = TurnOutcome::Failed;
            return Ran::Unsaved(Some(Unsaved { outcome, result }));
        }
    }
}

/// Notes that nobody knows how a turn ended, because the file did not take its end. Tries again until the file has the
/// note. `None`: the gateway stops before, and its next start notes it. Hermes: `recover_failed_settlement` in
/// `gateway/session_settlement_recovery.py`.
async fn note_as_unknown(gateway: &Gateway, row: &AdmissionRow) -> Option<AdmissionStatus> {
    let (epoch, generation) = (gateway.identity.epoch.into(), row.generation.unwrap_or(1));
    let mut pauses = EndPauses::of(&row.admission_id);
    loop {
        let id = row.admission_id.clone();
        let noted = gateway.storage.write(move |store| {
            match store.mark_admission_unknown(epoch, &id, generation) {
                Err(AdmissionError::Store(problem)) => Err(problem),
                other => Ok(other),
            }
        });
        let problem = match noted.await {
            Ok(status) => return Some(status.unwrap_or(AdmissionStatus::Unknown)),
            Err(problem) => problem,
        };
        let pause = pauses.of_the_note(&problem);
        if gateway.halt.comes_within(pause).await {
            return None;
        }
    }
}

/// The turn takes over the row of the question. A message of a program only has the name of its row.
async fn name_row(
    gateway: &Gateway,
    id: &SavedId,
    question: &mut StoredMessage,
) -> Result<(), String> {
    let Some(uid) = question.uid.clone() else {
        return Ok(());
    };
    let owner = id.clone();
    let row = gateway.storage.read(move |db| db.row_of(&owner, &uid));
    if let Some(row) = row.await.map_err(|problem| problem.to_string())? {
        question.id = row.into();
    }
    Ok(())
}

/// The newest part of a chat. It goes on if it had ended.
async fn live_part(gateway: &Gateway, id: &SavedId) -> Result<SavedId, StorageError> {
    let owner = id.clone();
    let tip = gateway.storage.read(move |db| db.compression_tip(&owner));
    let tip = tip.await?;
    let part = tip.clone();
    let reopened = gateway
        .storage
        .write(move |store| store.reopen_session_if_ended(&part));
    reopened.await?;
    Ok(tip)
}

/// Why a request got no turn.
enum Failed {
    /// Hermes breaks off. Only its log says why.
    Crash(&'static str),
    Told(String),
}

impl From<String> for Failed {
    fn from(problem: String) -> Self {
        Self::Told(problem)
    }
}

/// Runs the turn, and notes in the entry of the chat how it ended.
async fn run(
    api: &Arc<Api>,
    id: &SavedId,
    row: &AdmissionRow,
    saved: Saved,
    part: SavedId,
) -> Result<Ran, Failed> {
    let gateway = &api.gateway;
    let question = super::request::text_of_question(&saved.text).map_err(Failed::Crash)?;
    if gateway.api.has_left(id) {
        let begun = Begun::without_place(part);
        let end = run_all(api, id, row, saved, question, &begun).await?;
        return Ok(Ran::of(end));
    }
    let entry = Entry::of(gateway, Api::route_of(id.as_str()));
    let begun = entry
        .begin(gateway, id, part)
        .await
        .map_err(|problem| problem.to_string())?;
    if saved.text.is_number() || saved.text.is_boolean() {
        entry.end(gateway, begun, None).await;
        return Err(Failed::Crash("TypeError: the message has no len()"));
    }
    let ended = run_all(api, id, row, saved, question, &begun).await;
    let end = ended.as_ref().ok().and_then(Option::as_ref);
    entry.end(gateway, begun, end).await;
    Ok(Ran::of(ended?))
}

/// Opens the chat and runs the turn with all that follows from it.
async fn run_all(
    api: &Arc<Api>,
    id: &SavedId,
    row: &AdmissionRow,
    saved: Saved,
    mut text: String,
    begun: &Begun,
) -> Result<Option<EndOfTurn>, String> {
    let gateway = &api.gateway;
    let route = if begun.has_no_place {
        Err(NO_MODEL_WITHOUT_PLACE.to_owned())
    } else {
        api.route_for(&Api::route_of(id.as_str()), &saved.settings)
            .await
    };
    let runtime = route
        .as_ref()
        .ok()
        .and_then(|route| Api::runtime_of(&saved.settings, route));
    let session = open(api, id, &begun.part, route).await?;
    let observers = gateway.api.with(row, |one| Arc::clone(&one.observers));
    let breaks_off = saved.breaks_off(id);
    // A turn that breaks off before its question is saved keeps the message as an empty text.
    let keeps_question = breaks_off.is_none_or(|place| place == BreaksOff::Context);
    let has_no_text = saved.has_no_text() && keeps_question;
    let mut history = saved
        .history
        .map(|messages| super::request::stored_messages(&messages));
    if saved.answers_the_last_question
        && let Some(question) = history.as_mut().and_then(|history| history.last_mut())
    {
        name_row(gateway, id, question).await?;
    }
    let mut turn = ApiTurn {
        history: history.map(Arc::new),
        question: if saved.answers_the_last_question {
            QuestionFrom::LastOfTheChat
        } else {
            QuestionFrom::Request
        },
        observers,
        runtime,
        breaks_off,
        has_no_text,
        shows_comments: chat_apps::shows_comments_to_programs(gateway.home.path()),
    };
    let claim = Claim {
        route: Api::route_of(id.as_str()),
        platform: "api_server".to_owned(),
        chat_id: id.as_str().to_owned(),
        user_id: "api".to_owned(),
    };
    let _slot = gateway.active.claim(claim).await?;
    let brought = turn.history.clone();
    let brought = brought.as_ref().map(|history| history.as_slice());
    let messages = begun.messages(gateway, brought).await;
    let end = loop {
        session.set_chat_app(chat_app(
            gateway,
            id,
            row,
            &saved.settings,
            &text,
            turn.clone(),
        ));
        let is_first = turn.question != QuestionFrom::TooLate;
        let told = begun.tell(gateway, messages.as_deref(), brought, &text, is_first);
        let Some(end) = run_turn(api, &session, row, &text, told).await? else {
            break None;
        };
        match &end.late {
            Some(Late::Next(next)) => {
                log_first_answer(id, &session, &end);
                text.clone_from(next);
                turn.question = QuestionFrom::TooLate;
                continue;
            }
            Some(Late::Dropped { .. }) => {
                let ends = gateway.ownership.wants_restart();
                let action = if ends { "restart" } else { "shutdown" };
                let route = session.route();
                info!(
                    target: RUN,
                    "Discarding pending follow-up for session {route} during gateway {action}"
                );
            }
            Some(Late::Postponed { .. }) => warn!(
                target: RUN,
                "Interrupt recursion depth {MOST_FOLLOWING} reached for session {} — queueing message instead of recursing.",
                session.route()
            ),
            None => {}
        }
        break Some(end);
    };
    close_old(gateway, &session);
    Ok(end)
}

/// Hermes tries to send the first answer through the chat app of the API server before the next turn, and this one
/// cannot send.
fn log_first_answer(id: &SavedId, session: &Session, end: &EndOfTurn) {
    const BASE: &str = "gateway.platforms.base";
    const CANNOT: &str = "API server uses HTTP request/response, not send()";
    if end.is_interrupted || end.response.is_empty() {
        return;
    }
    info!(
        target: RUN,
        "Queued follow-up for session {}: final stream delivery not confirmed; sending first response before continuing.",
        session.route()
    );
    warn!(target: BASE, "[Api_Server] Send failed: {CANNOT} — trying plain-text fallback");
    error!(target: BASE, "[Api_Server] Fallback send also failed: {CANNOT}");
    warn!(target: RUN, "Queued-lane final send to {id} failed: {CANNOT}");
}

/// Runs one turn of the request. `None`: it has no end.
async fn run_turn(
    api: &Api,
    session: &Arc<Session>,
    row: &AdmissionRow,
    text: &str,
    told: Option<(String, String)>,
) -> Result<Option<EndOfTurn>, String> {
    let gateway = &api.gateway;
    let (for_model, saved) = told.unzip();
    let wire = |text: &str| WireText::from(Wtf8::new(text));
    let outbox = Outbox::of_whole_answers();
    let refused = |refusal: crate::gateway::rpc::Refusal| refusal.to_string();
    session.watch(&outbox).await.map_err(refused)?;
    let submission = SubmissionId::from(random_hex());
    let message = NewMessage {
        submission_id: submission.clone(),
        text: wire(saved.as_deref().unwrap_or(text)),
        text_for_model: for_model.as_deref().map(wire),
        options: MessageOptions {
            is_finite: None,
            is_unattended: false,
            is_from_hermes: false,
            takes_many_questions: false,
            surface: None,
            admission: TurnAdmission::PreClaimed {
                admission_id: row.admission_id.clone(),
                generation: row.generation.unwrap_or(1),
            },
        },
    };
    if let Err(problem) = session.submit(&outbox, message).await {
        session.forget(&outbox);
        return Err(problem.to_string());
    }
    let limit = api.longest_silence();
    let work = Arc::clone(session).work(Arc::clone(&gateway.llm));
    let mut work = gateway.turns.spawn(work);
    let mut looks = interval(BETWEEN_LOOKS);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut gave_up = false;
    loop {
        tokio::select! {
            // The steps go to the observers. This only keeps the box empty.
            _ = outbox.take() => {}
            ended = &mut work => {
                ended.map_err(|problem| problem.to_string())?;
                break;
            }
            _ = looks.tick(), if !gave_up => gave_up = stop_if_silent(session, limit),
        }
    }
    session.forget(&outbox);
    Ok(session.end_of(&submission))
}

/// Stops a turn that did nothing for too long. Returns whether it did.
fn stop_if_silent(session: &Session, limit: Option<Duration>) -> bool {
    let (Some(limit), Some((_, silent))) = (limit, session.running_for()) else {
        return false;
    };
    if silent < limit {
        return false;
    }
    let Some(work) = session.work_so_far() else {
        return false;
    };
    let gave_up = chat_apps::GaveUp {
        limit,
        silent,
        tool: session.open_tool(),
        work,
    };
    gave_up.log(&session.route());
    session.give_up_turn(Some(gave_up.text()))
}

/// Forgets the oldest chats that nobody works in.
fn close_old(gateway: &Gateway, session: &Session) {
    let mut open = lock(&gateway.api.open);
    let id = session.id();
    open.retain(|other| other != id);
    open.push_back(id.clone());
    while open.len() > MOST_OPEN {
        let Some(oldest) = open.pop_front() else {
            return;
        };
        if gateway
            .any_session(&oldest)
            .is_some_and(|session| !session.has_work(|_| false))
        {
            gateway.remove_session(&oldest);
        }
    }
}

async fn open(
    api: &Api,
    id: &SavedId,
    part: &SavedId,
    route: Result<Route, String>,
) -> Result<Arc<Session>, String> {
    let gateway = &api.gateway;
    let name: SessionId = id.to_string().into();
    if let Some(session) = gateway.any_session(&name) {
        if session.goes_to(&route) && session.part() == *part {
            return Ok(session);
        }
        gateway.remove_session(&name);
    }
    let asked = part.clone();
    let saved = gateway.storage.read(move |db| db.session(&asked)).await;
    let saved = saved
        .map_err(|problem| problem.to_string())?
        .ok_or("The chat is not in state.db")?;
    let cwd = chat_apps::folder_of(&api.live.now());
    let start = Start::New {
        wanted: None,
        toolsets: None,
        has_named_folder: false,
    };
    let agent = gateway
        .chat_agent(part.clone(), "api_server", cwd.clone(), start)
        .await?;
    let about = About {
        id: name,
        part: Part {
            id: part.clone(),
            started_at: saved.started_at.as_secs_f64(),
        },
        saved_id: id.clone(),
        request: Request::Known(Map::new()),
        gateway: Arc::clone(&gateway.identity),
        owner: gateway.identity.user.clone(),
        source: "api_server".to_owned(),
        cwd,
        route,
        agent: Some(agent),
    };
    let turns = (saved.generation.into(), saved.revision.into());
    Ok(gateway.add_session(about, turns, Vec::new()))
}

fn chat_app(
    gateway: &Gateway,
    id: &SavedId,
    row: &AdmissionRow,
    settings: &TurnSettings,
    text: &str,
    api: ApiTurn,
) -> ChatApp {
    let source = source_of(id.as_str());
    ChatApp {
        route: Api::route_of(id.as_str()),
        scope: scope_in(gateway.home.path()),
        platform: "api_server".to_owned(),
        chat_type: "dm".to_owned(),
        chat_id: id.as_str().to_owned(),
        user_id: "api".to_owned(),
        actor_id: "api".to_owned(),
        message_id: row.request_id.clone(),
        origin: chat_apps::origin_of(&source),
        // The request has the whole text beside the one of the agent, and no room adds something.
        context: settings
            .system_prompt
            .as_ref()
            .and_then(Value::as_str)
            .map_or_else(String::new, str::to_owned),
        own_prompt: Some(String::new()),
        words: Some(text.to_owned()).filter(|text| !text.is_empty()),
        api: Some(api),
        ..ChatApp::default()
    }
}
