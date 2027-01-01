//! `/v1/runs`: a program starts a turn, and then looks at it, follows it, answers its questions or stops it.
//!
//! Ported from `gateway/platforms/api_server_runs.py` and `api_server_authority_runs.py` of Hermes Agent v1.0.8 (MIT,
//! see test-kit/HERMES-LICENSE).

use std::{
    sync::{Arc, atomic::Ordering::SeqCst},
    time::{Duration, Instant},
};

use axum::{http::StatusCode, response::Response};
use ferrmes_approval::PromptAnswer;
use ferrmes_channels::{ApiCall, ApiFront, api_json, python_text};
use ferrmes_storage::{
    AdmissionError, AdmissionRow, AdmissionStatus, UnknownBoundary, profile_lock::process_stat,
};
use ferrmes_tools::json_fmt::{canonical_json, python_int, sha256_hex};
use ferrmes_types::SessionId as SavedId;
use serde_json::{Map, Value, json};
use tokio::{
    task::spawn_blocking,
    time::{sleep, timeout},
};
use tracing::{debug, error};

use super::{
    Api, LOG, crash, crash_by,
    model::{Overrides, metadata},
    reply::{Events, Gone, Kind, Refused, SERVER_ERROR, events, frame, put_header, put_name},
    request::{field, plain_text, read_body, refuse_pictures},
    responses::as_name,
    run_keys::{Found, Key, Owner, RunKeys, SavedRun, is_terminal},
    run_table::{Fields, Follower, Runs, event, fields},
    saved_header,
    turns::{
        Admitted, ApiRefusal, ApiResult, NewTurn, Seen, TurnSettings, Unsaved,
        forget_what_it_brought, now,
    },
};
use crate::gateway::{
    Gateway, active_sessions,
    config::Config,
    ids::{AdmissionId, SessionId, random_hex},
    is_python_truthy,
    rpc::Refusal,
    session::{Observed, Session, Wants, lost_turn_boundary},
    text::strip,
};

/// How long one part of the events waits for a caller that does not read (`_RUN_STREAM_WRITE_TIMEOUT`).
const TIME_TO_WRITE: Duration = Duration::from_secs(5);
/// `CHAT_COMPLETIONS_SSE_KEEPALIVE_SECONDS`
pub(super) const BETWEEN_SIGNS: Duration = Duration::from_secs(10);
const A_MOMENT: Duration = Duration::from_millis(50);
/// How many moments the events wait for a run that is about to begin.
const MOMENTS_FOR_A_RUN: usize = 20;
/// The name of a conversation in an answer.
pub(super) const CONVERSATION: &str = "x-hermes-session-key";

/// The chat that a new run goes on with.
struct Past {
    history: Vec<Value>,
    instructions: Value,
    /// The chat of the response that the request goes on from.
    session: Option<String>,
    /// The same before its next generation.
    walked_from: Option<String>,
}

/// An accepted run, before its turn.
struct Launched {
    id: String,
    admitted: Admitted,
    /// What the request says about the model.
    requested: Option<Value>,
    route_source: &'static str,
    front: ApiFront,
}

/// What the end of a run says about its turn (`terminal_run_status`).
pub(super) fn end_of(result: &Map<String, Value>) -> (&'static str, Fields) {
    let is_on = |name: &str| is_python_truthy(field(result, name));
    let (was_stopped, is_partial) = (is_on("interrupted"), is_on("partial"));
    let has_finished = !was_stopped
        && !is_partial
        && !is_on("failed")
        && result.get("completed") != Some(&Value::Bool(false));
    let mut about = fields(json!({
        "completed": has_finished, "partial": is_partial, "interrupted": was_stopped,
    }));
    if !has_finished && is_on("turn_exit_reason") {
        let reason = python_text(field(result, "turn_exit_reason"));
        about.insert("turn_exit_reason".to_owned(), reason.into());
    }
    if is_on("pending_steer") {
        let text = field(result, "pending_steer").clone();
        about.insert("pending_steer".to_owned(), text);
    }
    let status = match (was_stopped, has_finished) {
        (true, _) => "cancelled",
        (false, true) => "completed",
        (false, false) => "failed",
    };
    (status, about)
}

/// `_owner_alive`: whether the program that began a run still runs.
fn is_alive(owner: Owner) -> bool {
    /// Two programs of Hermes read the time of a start a little differently (`START_TIME_DRIFT_TOLERANCE`).
    const MOST_APART: u64 = 200;
    let Some(pid) = u32::try_from(owner.pid).ok().filter(|pid| *pid > 0) else {
        return false;
    };
    active_sessions::exists(pid)
        && (owner.started == 0 || {
            let began = process_stat(&pid.to_string()).map_or(0, |stat| stat.start_time);
            began.abs_diff(u64::try_from(owner.started).unwrap_or(0)) <= MOST_APART
        })
}

/// This program.
fn this_program() -> Owner {
    Owner {
        pid: std::process::id().into(),
        started: process_stat("self").map_or(0, |stat| i64::try_from(stat.start_time).unwrap_or(0)),
    }
}

/// `_accepted_response`
fn accepted(run: &str, status: &Value, conversation: Option<&str>, is_replay: bool) -> Response {
    let body = json!({"run_id": run, "status": status, "replayed": is_replay});
    let mut response = api_json(StatusCode::ACCEPTED, &body);
    if is_replay {
        put_header(&mut response, "idempotency-replayed", "true");
    }
    if let Some(name) = conversation {
        put_name(&mut response, CONVERSATION, name);
    }
    response
}

impl Runs {
    /// The file of the named runs.
    async fn keys(&self, gateway: &Gateway) -> Result<&Arc<RunKeys>, String> {
        let open = || async {
            let settings = gateway.read_settings().await;
            let home = gateway.home.path().to_owned();
            let settings = settings.map_or_else(
                |_| ferrmes_storage::DatabaseSettings::unreadable(),
                |settings| Config::database(&settings, &home),
            );
            let keys = spawn_blocking(move || RunKeys::open(&home, &settings)).await;
            let keys = keys.map_err(|problem| problem.to_string());
            keys.and_then(|keys| keys.map_err(|problem| problem.to_string()))
                .map(Arc::new)
        };
        self.keys.get_or_try_init(open).await
    }
}

/// The model that the request asks for, and what chooses the one of the run.
fn source_of_model(has_route: bool, asked: &Overrides) -> (Option<Value>, &'static str) {
    let requested = (asked.model.is_some() || asked.provider.is_some())
        .then(|| json!({"provider": asked.provider, "model": asked.model}));
    let source = match &requested {
        _ if has_route => "model_routes",
        Some(_) => "raw_request",
        None => "global",
    };
    (requested, source)
}

impl Api {
    /// Which callers may see the runs of this one.
    pub(super) fn scope(&self, call: &ApiCall) -> String {
        self.settings.caller_scope(call.prefix.as_deref())
    }

    /// Works with the file of the named runs. A file that fails ends the request.
    pub(super) async fn with_keys<T: Send + 'static>(
        &self,
        work: impl FnOnce(&RunKeys) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, Refused> {
        self.try_keys(work).await.map_err(crash_by)
    }

    async fn try_keys<T: Send + 'static>(
        &self,
        work: impl FnOnce(&RunKeys) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        let keys = Arc::clone(self.runs.keys(&self.gateway).await?);
        let done = spawn_blocking(move || work(&keys)).await;
        let done = done.map_err(|problem| problem.to_string())?;
        done.map_err(|problem| problem.to_string())
    }

    /// Whether the named runs outlive the gateway.
    pub(super) async fn keeps_run_keys(&self) -> bool {
        let keys = self.runs.keys(&self.gateway).await;
        keys.is_ok_and(|keys| keys.is_durable)
    }

    async fn save_status(&self, id: &str) {
        let (runs, name) = (Arc::clone(&self.runs), id.to_owned());
        let saved = self.try_keys(move |keys| keys.update(&name, || runs.status_of(&name)));
        if let Err(problem) = saved.await {
            error!(target: LOG, { python.details = problem }, "[api_server] failed to persist idempotent run status {id}");
        }
    }

    /// The new state of a run (`_set_run_status`).
    pub(super) async fn set_run_status(&self, id: &str, status: &str, about: Fields) {
        if self.runs.set_status(id, status, about) {
            self.save_status(id).await;
        }
    }

    /// Marks the open runs, because the gateway began to stop.
    pub(super) async fn mark_stop_of_runs(&self) {
        for id in self.runs.mark_stop() {
            self.save_status(&id).await;
        }
    }

    /// Marks the runs that the gateway ends now.
    pub(super) async fn interrupt_runs(&self) {
        for id in self.runs.interrupt() {
            self.save_status(&id).await;
        }
    }

    fn no_run(&self, id: &str) -> Refused {
        let message = format!("Run not found: {id}");
        self.refuse(StatusCode::NOT_FOUND, &message, Kind::code("run_not_found"))
    }

    /// The answer for a request that the queue refuses (`store_error_response`).
    pub(super) fn not_accepted(&self, refusal: &ApiRefusal) -> Refused {
        let reason = refusal.reason();
        if *refusal == ApiRefusal::Queued {
            // The request runs later. A program that sends it again would get it twice.
            let kind = Kind {
                group: SERVER_ERROR,
                ..Kind::code(reason)
            };
            let message = refusal.to_string();
            let mut response = self.refuse(StatusCode::SERVICE_UNAVAILABLE, &message, kind);
            put_header(&mut response.0, "x-should-retry", "false");
            return response;
        }
        let status = match reason {
            "invalid_params" => StatusCode::BAD_REQUEST,
            "runtime_draining" | "storage_unavailable" | "chain_moved" => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            _ => StatusCode::CONFLICT,
        };
        let mut response = self.refuse(status, reason, Kind::code(reason));
        if status == StatusCode::SERVICE_UNAVAILABLE {
            put_header(&mut response.0, "retry-after", "1");
        }
        response
    }

    /// The same where Hermes does not expect that the file fails.
    pub(super) fn not_accepted_or_broken(&self, refusal: &ApiRefusal) -> Refused {
        match refusal {
            ApiRefusal::Store { log, .. } => crash_by(log.as_str()),
            refusal => self.not_accepted(refusal),
        }
    }

    /// The accepted request of a run (`run_admission`).
    pub(super) async fn run_admission(&self, id: &str) -> Result<Option<AdmissionRow>, ApiRefusal> {
        let (admission, id) = (self.runs.admission_of(id), id.to_owned());
        let rows = self.gateway.storage.read(move |db| match admission {
            Some(admission) => Ok(Vec::from_iter(db.live_api_admission(&admission)?)),
            None => db.live_api_admissions(&id),
        });
        let mut rows = rows.await?;
        if rows.len() > 1 {
            return Err(ApiRefusal::because("admission_conflict"));
        }
        Ok(rows.pop())
    }

    /// What the durable queue says about a run (`run_projection`).
    async fn projection(&self, id: &str) -> Result<Option<Fields>, ApiRefusal> {
        let Some(row) = self.run_admission(id).await? else {
            return Ok(None);
        };
        let admission = row.admission_id.clone();
        let saved = self
            .gateway
            .storage
            .read(move |db| db.admission_result(&admission));
        let saved = saved.await?.map(|saved| ApiResult::of(&saved));
        let result = saved.as_ref().map(|saved| &saved.result);
        let is_on = |name| result.is_some_and(|result| is_python_truthy(field(result, name)));
        let outcome = row.outcome.as_deref();
        let mut status = match row.status {
            AdmissionStatus::Queued => Some("queued"),
            AdmissionStatus::Started => Some("running"),
            AdmissionStatus::Unknown => Some("unknown"),
            AdmissionStatus::Terminal if is_on("interrupted") || outcome == Some("interrupted") => {
                Some("cancelled")
            }
            AdmissionStatus::Terminal if is_on("failed") || is_on("error") => Some("failed"),
            AdmissionStatus::Terminal => match result {
                Some(result) if outcome == Some("completed") => Some(end_of(result).0),
                _ => outcome,
            },
        };
        let target = &row.target_session_id;
        let (mut shown, mut questions) = (Fields::new(), Vec::new());
        if row.status == AdmissionStatus::Started
            && let Some(session) = self.session_of(&row)
        {
            shown = session.progress_of(row.generation.unwrap_or(1));
            questions = session.questions_for_programs();
            if questions
                .iter()
                .any(|question| question["kind"] == "approval")
            {
                status = Some("waiting_for_approval");
            }
        }
        let nothing = Value::from("");
        let output = result.and_then(|result| result.get("final_response"));
        let usage = saved.as_ref().map(|saved| saved.usage.clone());
        shown.extend(fields(json!({
            "pending_controls": questions,
            "run_id": id,
            "status": status,
            "session_id": target.as_str(),
            "admission_id": row.admission_id,
            "execution_generation": row.generation,
            "output": output.unwrap_or(&nothing),
            "usage": usage.unwrap_or_default(),
        })));
        Ok(Some(shown))
    }

    /// The open chat of an accepted request.
    fn session_of(&self, row: &AdmissionRow) -> Option<Arc<Session>> {
        let name = SessionId::from(row.target_session_id.clone());
        self.gateway.any_session(&name)
    }

    /// The state of a run for its caller (`_durable_run_status`).
    async fn run_status(&self, scope: &str, id: &str) -> Result<Option<Fields>, Refused> {
        // Hermes lets a store that fails here end the request.
        let saved = self.projection(id).await;
        let saved = saved.map_err(|refusal| crash_by(refusal.to_string()))?;
        let known = self.runs.status_of(id);
        if let Some(saved) = saved {
            let mut status = fields(json!({"object": "hermes.run"}));
            for name in ["model", "runtime", "created_at"] {
                if let Some(value) = known.as_ref().and_then(|known| known.get(name)) {
                    status.insert(name.to_owned(), value.clone());
                }
            }
            status.extend(saved);
            return Ok(Some(status));
        }
        if known.is_some() {
            return Ok(known);
        }
        let (owner, run) = (scope.to_owned(), id.to_owned());
        let saved = self.with_keys(move |keys| keys.status_of(&owner, &run));
        let Some(SavedRun {
            mut status, owner, ..
        }) = saved.await?
        else {
            return Ok(None);
        };
        let is_lost = !is_terminal(&status) && !is_alive(owner);
        if is_lost {
            status.extend(fields(json!({
                "status": "interrupted",
                "error": "The gateway restarted before this run settled.",
                "last_event": "run.interrupted",
                "updated_at": now(),
            })));
        }
        self.runs.put_back(id, scope, &status);
        if is_lost {
            self.save_status(id).await;
        }
        Ok(Some(status))
    }

    /// Whether the caller may see a run (`_request_owns_run`).
    async fn owns_run(&self, scope: &str, id: &str) -> Result<bool, Refused> {
        if let Some(owner) = self.runs.owner_of(id) {
            return Ok(owner == scope);
        }
        let (owner, run) = (scope.to_owned(), id.to_owned());
        if self.with_keys(move |keys| keys.owns(&owner, &run)).await? {
            return Ok(true);
        }
        let row = match self.run_admission(id).await {
            Ok(row) => row,
            Err(refusal) if refusal.reason() == "storage_unavailable" => return Err(crash()),
            Err(_) => None,
        };
        let owner = row.and_then(|row| {
            let data = row.payload.get("api_turn_v1")?;
            let scope = data.get("run_owner_scope")?.to_text()?;
            Some(scope.to_string_lossy().into_owned())
        });
        Ok(owner.as_deref() == Some(scope))
    }

    /// The state of a run, if the caller may see it (`_load_owned_run`). `or_live`: a run without a state counts while a
    /// task works on it.
    async fn owned_run(&self, scope: &str, id: &str, or_live: bool) -> Result<Fields, Refused> {
        if !self.owns_run(scope, id).await? {
            return Err(self.no_run(id));
        }
        if let Some(status) = self.run_status(scope, id).await? {
            return Ok(status);
        }
        if or_live && self.runs.is_live(id) {
            self.set_run_status(id, "running", Fields::new()).await;
            return Ok(self.runs.status_of(id).unwrap_or_default());
        }
        Err(self.no_run(id))
    }

    /// `GET /v1/runs/{run_id}`
    pub(super) async fn get_run(&self, id: &str, call: ApiCall) -> Result<Response, Refused> {
        let status = self.owned_run(&self.scope(&call), id, true).await?;
        Ok(api_json(StatusCode::OK, &status.into()))
    }

    /// The chat before the question of a run (`_resolve_chained_history`).
    async fn past_of_run(&self, body: &Fields, input: &Value) -> Result<Past, Refused> {
        let mut past = Past {
            history: Vec::new(),
            instructions: field(body, "instructions").clone(),
            session: None,
            walked_from: None,
        };
        let (own, previous) = (
            field(body, "conversation_history"),
            field(body, "previous_response_id"),
        );
        if is_python_truthy(own) {
            let messages = own.as_array().ok_or_else(|| {
                let message = "'conversation_history' must be an array of message objects";
                self.bad_request(message, "")
            })?;
            for (place, message) in messages.iter().enumerate() {
                let (Some(role), Some(content)) = (message.get("role"), message.get("content"))
                else {
                    let message = format!(
                        "conversation_history[{place}] must have 'role' and 'content' fields"
                    );
                    return Err(self.bad_request(&message, ""));
                };
                past.history.push(json!({
                    "role": python_text(role), "content": python_text(content),
                }));
            }
            if is_python_truthy(previous) {
                debug!(
                    target: LOG,
                    "Both conversation_history and previous_response_id provided; using conversation_history"
                );
            }
        }
        if past.history.is_empty()
            && is_python_truthy(previous)
            && let Some(saved) = self.saved_response(&as_name(previous)?).await?
        {
            if let Value::Array(history) = field(&saved, "conversation_history") {
                past.history.clone_from(history);
            }
            past.session = field(&saved, "session_id").as_str().map(str::to_owned);
            if past.instructions.is_null() {
                past.instructions = field(&saved, "instructions").clone();
            }
        }
        if past.history.is_empty()
            && let Some((_, before)) = input.as_array().and_then(|input| input.split_last())
        {
            for message in before {
                let (role, content) = (&message["role"], &message["content"]);
                if !is_python_truthy(role) || !is_python_truthy(content) {
                    continue;
                }
                let content = match content {
                    Value::Array(parts) => {
                        let parts = parts.iter().filter(|part| part["type"] == "text");
                        let texts =
                            parts.map(|part| part.get("text").map_or(Some(""), Value::as_str));
                        let texts: Option<Vec<_>> = texts.collect();
                        texts.ok_or_else(crash)?.join(" ")
                    }
                    other => python_text(other),
                };
                past.history.push(json!({"role": role, "content": content}));
            }
        }
        let root = past.session.take();
        past.session = self.continued(root.as_deref(), None).await?;
        past.walked_from = root.filter(|root| past.session.as_ref().is_some_and(|now| now != root));
        Ok(past)
    }

    /// The generation of a chain of responses that nobody deleted (`continued_session`).
    pub(super) async fn continued(
        &self,
        chain: Option<&str>,
        request: Option<&str>,
    ) -> Result<Option<String>, Refused> {
        let Some(chain) = chain.filter(|chain| !chain.is_empty()) else {
            return Ok(None);
        };
        let (chain, request) = (chain.to_owned(), request.map(str::to_owned));
        let read = self
            .gateway
            .storage
            .read(move |db| db.first_api_generation(&chain, request.as_deref()));
        let found = read
            .await
            .map_err(|problem| self.not_accepted(&problem.into()))?;
        Ok(Some(found))
    }

    /// The live part of a chat that a caller named (`_resolve_live_session_id`).
    pub(super) async fn live_part(&self, session: String) -> String {
        let Ok(id) = SavedId::new(session.as_str()) else {
            return session;
        };
        let found = self.gateway.storage.read(move |db| db.resume_target(&id));
        match found.await {
            Ok(found) => found.to_string(),
            Err(problem) => {
                debug!(
                    target: LOG,
                    "/v1/runs live-session resolve failed for {session}\n{}", problem.log_message()
                );
                session
            }
        }
    }

    /// `POST /v1/runs`
    pub(super) async fn start_run(
        self: &Arc<Self>,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        let place = self.take_place()?;
        let conversation = Self::conversation_key(&call)?;
        let body = read_body(&mut call).await;
        let body = body.ok_or_else(|| self.bad_request("Invalid JSON", ""))?;
        self.refuse_room_fields(&body)?;
        let scope = self.scope(&call);
        let name = strip(&call.header("idempotency-key")).to_owned();
        let key = self.key_of(&name, &scope, &body, conversation.as_deref())?;
        let Value::Object(body) = body else {
            return Err(crash());
        };
        let input = field(&body, "input");
        let message = self.message_of_run(input)?;
        let author = self.author_of(&body)?;
        let past = self.past_of_run(&body, input).await?;
        let asked = Some(field(&body, "session_id")).filter(|id| is_python_truthy(id));
        let session = asked.map(python_text).or_else(|| past.session.clone());
        let conversation_name = conversation.as_deref();
        let chat = conversation_name.or(session.as_deref());
        let chosen = self.select_route(&body, field(&body, "model"), true, chat);
        let (route, overrides) = chosen.await?;
        if let Some(key) = key.clone() {
            let found = self.with_keys(move |keys| keys.look_up(&key)).await?;
            if let Some(answer) = self.replay(&scope, found, conversation_name).await? {
                return Ok(answer);
            }
        }
        Self::check_limit(&call)?;
        let id = format!("run_{}", random_hex());
        let declared = conversation.clone().filter(|_| session.is_none());
        if declared.is_some() {
            saved_header(&call, CONVERSATION)?;
        }
        let selected = self.chat_of_run(session, declared.clone()).await?;
        let session = selected.unwrap_or_else(|| id.clone());
        // The turn reads the saved chat itself, unless the request has its own one.
        let reads_the_chat =
            !is_python_truthy(field(&body, "previous_response_id")) && past.history.is_empty();
        let model = body.get("model").cloned();
        let model = model.unwrap_or_else(|| self.own_name().into());
        let first = self.runs.add(&id, &scope, &session, &model);
        if let Some(key) = key.clone() {
            let found = self.take_key(key, &id, first).await?;
            if found != Found::Nothing {
                let answer = self.replay(&scope, found, conversation_name).await?;
                return answer.ok_or_else(crash);
            }
        }
        let (requested, route_source) = source_of_model(route.is_some(), &overrides);
        let turn = NewTurn {
            walked_from: past
                .walked_from
                .filter(|_| past.session.as_ref() == Some(&session)),
            session: Some(session),
            declared_key: declared,
            caller_key: conversation.clone(),
            text: message,
            history: (!reads_the_chat).then_some(past.history),
            settings: TurnSettings {
                system_prompt: Some(past.instructions.clone())
                    .filter(|instructions| !instructions.is_null()),
                requested_model: overrides.model,
                requested_provider: overrides.provider,
                model_options: overrides.model_options,
                route,
                history_delivery: Some(if reads_the_chat { "1" } else { "" }.to_owned()),
                ..TurnSettings::default()
            },
            owner_scope: Some(scope),
            author,
            is_always_answerable: true,
            run_id: Some(id.clone()),
            ..NewTurn::default()
        };
        let admitted = match self.admit_run(&id, turn).await {
            Ok(admitted) => admitted,
            Err(refusal) => {
                self.runs.forget(&id);
                if let Some(key) = key {
                    self.with_keys(move |keys| keys.forget(&key)).await?;
                }
                return Err(self.not_accepted(&refusal));
            }
        };
        let launched = Launched {
            id: id.clone(),
            admitted,
            requested,
            route_source,
            front: call.server.clone(),
        };
        drop(place);
        let (api, live) = (Arc::clone(self), self.runs.begin(&id));
        tokio::spawn(async move {
            api.work_on_run(launched).await;
            drop(live);
            api.gateway.turns_changed.notify_one();
        });
        Ok(accepted(&id, &"started".into(), conversation_name, false))
    }

    /// Gives the name of the request to this run. The run is gone if another request has the name.
    async fn take_key(&self, key: Key, run: &str, about: Fields) -> Result<Found, Refused> {
        let id = run.to_owned();
        let taken = self.with_keys(move |keys| keys.reserve(&key, &id, &about, this_program()));
        let found = taken.await.inspect_err(|_| self.runs.forget(run))?;
        if found == Found::Nothing {
            self.runs.set_keyed(run);
        } else {
            self.runs.forget(run);
        }
        Ok(found)
    }

    /// The name that the caller gave its request.
    fn key_of(
        &self,
        name: &str,
        scope: &str,
        body: &Value,
        conversation: Option<&str>,
    ) -> Result<Option<Key>, Refused> {
        let is_visible = |letter: char| ('!'..='~').contains(&letter);
        if name.chars().count() > 255 || !name.chars().all(is_visible) {
            return Err(self.bad_request(
                "Idempotency-Key must be 1-255 visible ASCII characters",
                "invalid_idempotency_key",
            ));
        }
        Ok((!name.is_empty()).then(|| {
            let whole = json!({
                "body": body, "gateway_session_key": conversation.unwrap_or_default(),
            });
            Key {
                scope: scope.to_owned(),
                name: name.to_owned(),
                fingerprint: sha256_hex(&canonical_json(&whole)),
            }
        }))
    }

    /// The chat of a new run: the one that the request names, or else the last one of this conversation.
    async fn chat_of_run(
        &self,
        session: Option<String>,
        declared: Option<String>,
    ) -> Result<Option<String>, Refused> {
        let selected = match (session, declared) {
            (Some(session), _) => Some(session),
            (None, Some(name)) => {
                let found = self
                    .gateway
                    .storage
                    .read(move |db| db.declared_session(&name));
                found.await.map_err(|_| crash())?
            }
            (None, None) => None,
        };
        Ok(match selected {
            Some(session) => Some(self.live_part(session).await),
            None => None,
        })
    }

    /// The question of a new run (`_run_user_message`).
    fn message_of_run(&self, input: &Value) -> Result<Value, Refused> {
        if !is_python_truthy(input) {
            return Err(self.bad_request("Missing 'input' field", ""));
        }
        let message = match input {
            Value::String(_) => input.clone(),
            Value::Array(input) => {
                let last = input.last().and_then(Value::as_object).ok_or_else(crash)?;
                last.get("content").cloned().unwrap_or_else(|| "".into())
            }
            _ => "".into(),
        };
        if !is_python_truthy(&message) {
            return Err(self.bad_request("No user message found in input", ""));
        }
        refuse_pictures(&message).map_err(|problem| self.wrong_part(&problem, "input"))?;
        Ok(message)
    }

    /// The fields of a room come from its grant, and no caller may write them itself.
    pub(super) fn refuse_room_fields(&self, body: &Value) -> Result<(), Refused> {
        let has = |name: &str| body.as_object().is_some_and(|body| body.contains_key(name));
        if has("hosted_room_dispatch") || has("_room_execution_policy") {
            return Err(self.refuse(
                StatusCode::FORBIDDEN,
                "hosted_room_dispatch and _room_execution_policy require a room grant.",
                Kind::code("room_grant_required"),
            ));
        }
        Ok(())
    }

    /// Accepts the turn of a run. A failure after the turn was saved does not lose it.
    async fn admit_run(self: &Arc<Self>, id: &str, turn: NewTurn) -> Result<Admitted, ApiRefusal> {
        let refusal = match self.admit(turn).await {
            Ok(admitted) => return Ok(admitted),
            Err(refusal) => refusal,
        };
        if refusal.reason() == "storage_unavailable"
            && let Ok(Some(row)) = self.run_admission(id).await
        {
            let session = SavedId::new(row.target_session_id.as_str());
            return session
                .map(|session| Admitted { session, row })
                .map_err(|_| refusal);
        }
        Err(refusal)
    }

    /// The answer for a name that another run has (`_replay_or_conflict`). `None`: the name is free.
    async fn replay(
        &self,
        scope: &str,
        found: Found,
        conversation: Option<&str>,
    ) -> Result<Option<Response>, Refused> {
        let saved = match found {
            Found::Nothing => return Ok(None),
            Found::Other => {
                return Err(self.refuse(
                    StatusCode::CONFLICT,
                    "Idempotency-Key was already used with a different request payload",
                    Kind::code("idempotency_key_conflict"),
                ));
            }
            Found::Same(saved) => saved,
        };
        let status = self.run_status(scope, &saved.run_id).await?;
        let status = status
            .filter(|status| !status.is_empty())
            .unwrap_or(saved.status);
        let status = status.get("status").cloned();
        let status = status.unwrap_or_else(|| "queued".into());
        Ok(Some(accepted(&saved.run_id, &status, conversation, true)))
    }

    /// Follows the turn of a run to its end (`_execute_run`).
    async fn work_on_run(self: &Arc<Self>, run: Launched) {
        let (id, began) = (&*run.id, Instant::now());
        // The gateway can stop between the acceptance and here.
        if self.runs.was_interrupted(id) {
            return self
                .end_run(id, "interrupted", Fields::new(), Fields::new())
                .await;
        }
        self.set_run_status(id, "running", Fields::new()).await;
        if self.runs.is_stopping(id) {
            return self
                .end_run(id, "cancelled", Fields::new(), Fields::new())
                .await;
        }
        let turn = match self.follow_turn(id, run.admitted).await {
            Ok(turn) => turn,
            Err(refusal @ ApiRefusal::Queued) => {
                // The next gateway runs it. A failure here would make the caller send it again.
                let last = fields(json!({"last_event": "run.queued"}));
                self.set_run_status(id, "queued", last).await;
                let about = fields(json!({"message": refusal.to_string()}));
                return self.runs.tell(id, "run.queued", about);
            }
            Err(refusal) => {
                error!(target: LOG, { python.details = refusal.log_message() }, "[api_server] run {id} failed");
                let about = fields(json!({"error": self.redact(refusal.reason())}));
                return self.end_run(id, "failed", about, Fields::new()).await;
            }
        };
        run.front.record_run(turn.total_tokens(), began.elapsed());
        let (status, end) = end_of(&turn.result);
        if status == "cancelled" {
            return self.end_run(id, status, Fields::new(), end).await;
        }
        if is_python_truthy(field(&turn.result, "failed")) {
            let problem = match field(&turn.result, "error") {
                problem if is_python_truthy(problem) => python_text(problem),
                _ => "agent run failed".to_owned(),
            };
            let about = fields(json!({"error": self.redact(&problem)}));
            return self.end_run(id, "failed", about, end).await;
        }
        let runtime = match field(&turn.usage, "runtime") {
            runtime if is_python_truthy(runtime) => runtime,
            _ => field(&turn.result, "runtime"),
        };
        let requested = run.requested.unwrap_or_default();
        let runtime = metadata(runtime, &requested, run.route_source, "");
        let output = turn.result.get("final_response").cloned();
        let about = fields(json!({
            "output": output.unwrap_or_else(|| "".into()), "usage": turn.usage, "runtime": runtime,
        }));
        self.end_run(id, status, about, end).await;
    }

    async fn follow_turn(
        self: &Arc<Self>,
        id: &str,
        admitted: Admitted,
    ) -> Result<ApiResult, ApiRefusal> {
        let mut turn = self.watch(admitted, Wants::Questions).await?;
        loop {
            match turn.next().await {
                Seen::End(end) => return end,
                Seen::Step(step) => self.show_step(id, step),
            }
        }
    }

    fn show_step(&self, id: &str, step: Observed) {
        let with_call = |mut about: Fields, call: &str| {
            if !call.is_empty() {
                about.insert("tool_call_id".to_owned(), call.into());
            }
            about
        };
        match step {
            Observed::Text(text) => {
                self.runs
                    .tell(id, "message.delta", fields(json!({"delta": text})));
            }
            Observed::ToolStarted { call, preview } => {
                let about = json!({"tool": call.tool, "preview": preview.unwrap_or_default()});
                let about = with_call(fields(about), &call.id);
                self.runs.show(id, "tool.started", about);
            }
            Observed::ToolEnded { call, is_error, .. } => {
                let about = json!({"tool": call.tool, "duration": 0, "error": is_error});
                let mut about = with_call(fields(about), &call.id);
                about.insert("preview".to_owned(), "".into());
                self.runs.show(id, "tool.completed", about);
            }
            Observed::Question { kind, payload } => self.runs.tell(id, kind, fields(payload)),
            Observed::Thoughts(_) | Observed::Status { .. } | Observed::Comment { .. } => {}
        }
    }

    /// The last state of a run and its last event (`_finish`).
    async fn end_run(&self, id: &str, status: &str, about: Fields, end: Fields) {
        let (status, about, end) = if self.runs.was_interrupted(id) {
            ("interrupted", Runs::interruption(), Fields::new())
        } else {
            (status, about, end)
        };
        let name = format!("run.{status}");
        let mut state = about.clone();
        state.insert("last_event".to_owned(), name.clone().into());
        state.extend(end.clone());
        self.set_run_status(id, status, state).await;
        let mut shown = about;
        shown.extend(end);
        self.runs.tell(id, &name, shown);
    }

    /// `GET /v1/runs/{run_id}/events`
    pub(super) async fn run_events(
        self: &Arc<Self>,
        id: &str,
        call: ApiCall,
    ) -> Result<Response, Refused> {
        if !self.owns_run(&self.scope(&call), id).await? {
            return Err(self.no_run(id));
        }
        let mut moments = 0..MOMENTS_FOR_A_RUN;
        let stream = loop {
            if moments.next().is_none() {
                return Err(self.no_run(id));
            }
            if let Some(stream) = self.runs.stream_of(id) {
                break stream;
            }
            sleep(A_MOMENT).await;
        };
        let asked = match call.header("last-event-id") {
            last if last.is_empty() => call.query("last_seq"),
            last => Some(last),
        };
        let last = asked.as_deref().and_then(python_int);
        let last = last.map_or(-1, |last| i64::try_from(last.max(-1)).unwrap_or(i64::MAX));
        let follower = stream.follow(last);
        let (events, response) = events();
        let id = id.to_owned();
        tokio::spawn(async move {
            let asked = asked.map(|_| last);
            if write_events(&id, last, asked, follower, &events)
                .await
                .is_err()
            {
                debug!(target: LOG, "[api_server] SSE stream of run {id} ended early");
            }
        });
        Ok(response)
    }

    /// `POST /v1/runs/{run_id}/approval` and `…/clarify`
    pub(super) async fn answer_run(
        &self,
        id: &str,
        mut call: ApiCall,
        kind: &'static str,
    ) -> Result<Response, Refused> {
        self.owned_run(&self.scope(&call), id, false).await?;
        let body = if kind == "approval" {
            match read_body(&mut call).await {
                None => return Err(self.bad_request("Invalid JSON", "")),
                Some(Value::Object(body)) => body,
                Some(_) => return Err(crash()),
            }
        } else {
            self.read_object(&mut call).await?
        };
        let answer = self.answer_question(id, &body, kind).await;
        let answer = answer.map_err(|refusal| self.not_accepted(&refusal))?;
        let mut shown = fields(json!({"run_id": id}));
        shown.extend(answer);
        Ok(api_json(StatusCode::OK, &shown.into()))
    }

    /// `respond_run`
    async fn answer_question(
        &self,
        id: &str,
        body: &Fields,
        kind: &str,
    ) -> Result<Fields, ApiRefusal> {
        let because = |reason: &str| ApiRefusal::because(reason);
        let row = self.run_admission(id).await?;
        let row = row.ok_or_else(|| because("not_found"))?;
        let name = if kind == "approval" {
            "choice"
        } else {
            "answer"
        };
        let (Some(generation), Some(prompt_id), Some(choice), 3) = (
            body.get("execution_generation"),
            body.get("request_id"),
            body.get(name),
            body.len(),
        ) else {
            return Err(because("invalid_params"));
        };
        if row.status != AdmissionStatus::Started || generation.as_i64() != row.generation {
            return Err(because("stale_generation"));
        }
        let not_pending = || because("approval_not_pending");
        let session = self.session_of(&row).ok_or_else(not_pending)?;
        let questions = session.questions_for_programs();
        let is_open =
            |question: &Value| question["prompt_id"] == *prompt_id && question["kind"] == kind;
        if !questions.iter().any(is_open) {
            return Err(not_pending());
        }
        let answer = session.respond_as_owner(PromptAnswer {
            execution_generation: generation,
            prompt_id,
            choice,
        });
        let answer = answer
            .await
            .map_err(|refusal| because(&refusal.to_string()))?;
        let answer = serde_json::from_str(answer.get());
        Ok(answer.unwrap_or_default())
    }

    fn cannot_steer(&self, id: &str) -> Refused {
        let message = format!("Run is not currently accepting steer input: {id}");
        self.refuse(
            StatusCode::CONFLICT,
            &message,
            Kind::code("run_not_accepting_steer"),
        )
    }

    /// `POST /v1/runs/{run_id}/steer`
    pub(super) async fn steer_run(&self, id: &str, mut call: ApiCall) -> Result<Response, Refused> {
        let status = self.owned_run(&self.scope(&call), id, false).await?;
        let row = self.run_admission(id).await.map_err(|_| crash())?;
        let row = row.filter(|_| !self.runs.is_stopping(id));
        let (Some(row), true) = (row, field(&status, "status") == "running") else {
            return Err(self.cannot_steer(id));
        };
        let body = self.read_object(&mut call).await?;
        let texts = ["input", "message", "text"].map(|name| field(&body, name));
        let text = texts.into_iter().find(|text| is_python_truthy(text));
        let text = text.map_or_default(plain_text);
        let text = strip(&text);
        if text.is_empty() {
            return Err(self.bad_request(
                "Missing non-empty steer text; expected 'input', 'message', or 'text'.",
                "invalid_steer_input",
            ));
        }
        let steered = self.when_it_runs(&row, |session| session.steer(text));
        match steered.await {
            Ok(Some(true)) => {}
            Ok(Some(false)) => {
                let message = format!("Run did not accept steer text: {id}");
                return Err(self.refuse(
                    StatusCode::CONFLICT,
                    &message,
                    Kind::code("steer_not_accepted"),
                ));
            }
            Ok(None) => return Err(self.cannot_steer(id)),
            Err(_) => return Err(crash()),
        }
        let last = fields(json!({"last_event": "run.steered"}));
        self.set_run_status(id, "running", last).await;
        self.runs
            .tell(id, "run.steered", fields(json!({"accepted": true})));
        let body = json!({"object": "hermes.run.steer", "run_id": id, "accepted": true});
        Ok(api_json(StatusCode::OK, &body))
    }

    /// Does something with the turn of an accepted request that the queue gave out. Between that and the turn is a short
    /// time in which the chat opens. Then this waits. `None`: the turn has ended.
    async fn when_it_runs<T>(
        &self,
        row: &AdmissionRow,
        act: impl Fn(&Session) -> T,
    ) -> Result<Option<T>, ApiRefusal> {
        loop {
            if let Some(session) = self.session_of(row)
                && let Some((_, generation)) = session.running_part()
                && Some(generation) == row.generation
            {
                return Ok(Some(act(&session)));
            }
            let id = row.admission_id.clone();
            let now = self
                .gateway
                .storage
                .read(move |db| db.get_session_admission(&id));
            let is_waiting = now.await?.is_some_and(|now| {
                now.status == AdmissionStatus::Started && now.generation == row.generation
            });
            if !is_waiting {
                return Ok(None);
            }
            sleep(A_MOMENT).await;
        }
    }

    /// `POST /v1/runs/{run_id}/stop`
    pub(super) async fn stop_run(&self, id: &str, call: ApiCall) -> Result<Response, Refused> {
        self.owned_run(&self.scope(&call), id, true).await?;
        let stopped = self.stop_admission(id).await;
        let stopped = stopped.map_err(|refusal| self.not_accepted(&refusal))?;
        Ok(api_json(StatusCode::OK, &stopped))
    }

    pub(super) async fn stop_admission(&self, id: &str) -> Result<Value, ApiRefusal> {
        let not_found = || ApiRefusal::because("not_found");
        let mut row = self.run_admission(id).await?.ok_or_else(not_found)?;
        if row.status == AdmissionStatus::Queued {
            let epoch = self.gateway.identity.epoch.into();
            let admission = row.admission_id.clone();
            let cancelled = self
                .gateway
                .storage
                .write(move |store| Ok(store.cancel_session_input(epoch, &admission)));
            match cancelled.await? {
                Ok(_) => {
                    self.runs.set_stopping(id);
                    self.turns().end(&row.admission_id, Ok(()));
                    forget_what_it_brought(&self.gateway, &row.admission_id).await;
                    let shown = self.projection(id).await?;
                    return Ok(shown.map_or(Value::Null, Value::from));
                }
                // Its turn began between the look and the change.
                Err(AdmissionError::StaleGeneration) => {
                    row = self.run_admission(id).await?.ok_or_else(not_found)?;
                }
                Err(refusal) => return Err(refusal.into()),
            }
        }
        match row.status {
            AdmissionStatus::Started => {
                let generation = row.generation.unwrap_or(1).into();
                let stopped = self.when_it_runs(&row, |session| session.interrupt(generation));
                match stopped.await? {
                    Some(Ok(_)) => {}
                    Some(Err(refusal)) => return Err(ApiRefusal::because(&refusal.to_string())),
                    None => {
                        // The turn ended by itself a moment before.
                        debug!(target: LOG, "run {id} ended before its stop");
                    }
                }
                self.runs.set_stopping(id);
                Ok(json!({"run_id": id, "status": "stopping", "admission_id": row.admission_id}))
            }
            AdmissionStatus::Unknown => Err(ApiRefusal::because(ApiRefusal::UNKNOWN)),
            AdmissionStatus::Queued | AdmissionStatus::Terminal => {
                let shown = self.projection(id).await?;
                Ok(shown.map_or(Value::Null, Value::from))
            }
        }
    }

    /// `POST /v1/runs/{run_id}/resolve-unknown`: the caller takes note of a turn whose end nobody knows.
    pub(super) async fn resolve_unknown_run(
        &self,
        id: &str,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        self.owned_run(&self.scope(&call), id, false).await?;
        let body = read_body(&mut call).await;
        let receipt = self.resolve(id, body.as_ref()).await;
        let receipt = receipt.map_err(|refusal| self.not_accepted(&refusal))?;
        let mut shown = fields(json!({"run_id": id}));
        shown.extend(receipt);
        Ok(api_json(StatusCode::OK, &shown.into()))
    }

    async fn resolve(&self, id: &str, body: Option<&Value>) -> Result<Fields, ApiRefusal> {
        let because = |reason: &str| ApiRefusal::because(reason);
        let row = self.run_admission(id).await?;
        let row = row.ok_or_else(|| because("not_found"))?;
        let body = body.and_then(Value::as_object);
        let (Some(admission), Some(generation), Some(2)) = (
            body.and_then(|body| body.get("admission_id")),
            body.and_then(|body| body.get("execution_generation")),
            body.map(Map::len),
        ) else {
            return Err(because("invalid_params"));
        };
        if *admission != *row.admission_id {
            return Err(because("not_found"));
        }
        let generation = generation
            .as_i64()
            .ok_or_else(|| because("stale_generation"))?;
        let epoch: i64 = self.gateway.identity.epoch.into();
        let admission = row.admission_id.clone();
        // The turn can have an end that the file did not take. The open chat has to know about a turn without one.
        let unsaved = self.turns().unsaved(&admission);
        let in_chat = match self.session_of(&row) {
            Some(session) if unsaved.is_none() => {
                let id = AdmissionId::from(admission.clone());
                let discarded = session.discard(&id, Some(generation.into())).await;
                (!matches!(discarded, Err(Refusal::NotFound))).then_some(discarded)
            }
            _ => None,
        };
        if let Some(discarded) = in_chat {
            let receipt = discarded.map_err(|refusal| because(&refusal.to_string()))?;
            self.schedule_by_name(&row.target_session_id);
            return Ok(serde_json::from_str(receipt.get()).unwrap_or_default());
        }
        let settled = self.gateway.storage.write(move |store| {
            let boundary = lost_turn_boundary();
            let note = &boundary;
            let boundary = match &unsaved {
                Some(Unsaved { outcome, result }) => UnknownBoundary::Found {
                    note,
                    outcome: *outcome,
                    result,
                },
                None => UnknownBoundary::IfOpen(note),
            };
            Ok(store.resolve_unknown_session_input(epoch, &admission, generation, boundary, false))
        });
        let (settled, _) = settled.await??;
        self.turns().forget_unsaved(&settled.admission_id);
        self.schedule_by_name(&settled.target_session_id);
        Ok(fields(json!({
            "admission_id": settled.admission_id,
            "ref": {
                "profile_id": self.gateway.identity.profile_id,
                "session_id": settled.target_session_id.as_str(),
            },
            "sequence": settled.seq,
            "status": settled.status.as_str(),
            "outcome": settled.outcome,
            "authority_epoch": settled.owner_epoch.filter(|epoch| *epoch != 0).unwrap_or(epoch),
            "execution_generation": settled.generation,
        })))
    }

    /// Opens the files of the server, and forgets old runs from now on. An error says what is wrong with a file.
    pub(super) async fn begin(self: &Arc<Self>) -> Result<(), String> {
        self.open_responses().await?;
        self.runs.keys(&self.gateway).await?;
        if self.runs.has_sweeper.swap(true, SeqCst) {
            return Ok(());
        }
        let runs = Arc::downgrade(&self.runs);
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_secs(60)).await;
                let Some(runs) = runs.upgrade() else {
                    return;
                };
                runs.sweep(now());
            }
        });
        Ok(())
    }
}

/// Writes a part of the events, unless the caller does not read.
async fn write(events: &Events, text: String) -> Result<(), Gone> {
    timeout(TIME_TO_WRITE, events.write(text))
        .await
        .unwrap_or(Err(Gone))
}

/// Writes the events of a run for one caller.
async fn write_events(
    id: &str,
    last: i64,
    asked: Option<i64>,
    mut follower: Follower,
    events: &Events,
) -> Result<(), Gone> {
    const CLOSED: &str = ": stream closed\n\n";
    write(events, ": open\n\n".to_owned()).await?;
    let missed = std::mem::take(&mut follower.missed);
    if let Some((oldest, _)) = missed.first().filter(|(oldest, _)| *oldest > last + 1) {
        let mut about = fields(json!({"oldest_retained_seq": oldest}));
        if let Some(asked) = asked {
            about.insert("requested_seq".to_owned(), asked.into());
        }
        let event = event(id, "replay.truncated", about);
        write(events, frame(&event, None, None)).await?;
    }
    let numbered = |number: i64, event: &Value| {
        let mut event = event.clone();
        event["seq"] = number.into();
        frame(&event, None, Some(number))
    };
    for (number, event) in missed {
        let Some(event) = event else {
            return write(events, CLOSED.to_owned()).await;
        };
        write(events, numbered(number, &event)).await?;
    }
    if follower.is_late {
        return write(events, CLOSED.to_owned()).await;
    }
    loop {
        let text = match timeout(BETWEEN_SIGNS, follower.next()).await {
            Err(_) => ": keepalive\n\n".to_owned(),
            Ok(None) => {
                debug!(target: LOG, "[api_server] closing slow SSE subscriber for run {id}");
                return Ok(());
            }
            Ok(Some((_, None))) => return write(events, CLOSED.to_owned()).await,
            Ok(Some((number, Some(event)))) => numbered(number, &event),
        };
        write(events, text).await?;
    }
}
