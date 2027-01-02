//! The questions about permissions that the turns of a chat ask a person.
//!
//! Hermes: `gateway/session_pending_controls.py` and `gateway/session_prompt_restore.py`.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use ferrmes_approval::{
    ApprovalState, GatewayApprovalRequest, GatewayNotifyCb, PendingPrompts, PromptAnswer,
    PromptUpdate,
};
use ferrmes_storage::Reader;
use ferrmes_terminal_tool::SudoPrompt;
use ferrmes_types::Timestamp;
use serde_json::{Value, json, value::to_raw_value};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::{Observed, Session, State};
use crate::gateway::{
    ids::{Generation, SubscriptionId, random_hex},
    outbox::Outbox,
    rpc::{Answer, Refusal},
    storage::StorageError,
};

/// Decline error codes (`NOT_SHOWN_CODE = 4404` and JSON-RPC method-not-found `-32601`): a viewer
/// replying with one of these declines without settling the prompt for other attached viewers.
const DECLINE_CODES: [i64; 2] = [4404, -32601];

struct PendingSudo {
    tx: mpsc::Sender<String>,
    command: String,
    recipients: Vec<SubscriptionId>,
    declined: HashSet<SubscriptionId>,
}

/// The questions of one chat.
#[derive(Default)]
pub(super) struct Questions {
    /// Nothing until the record came from the file.
    open: Option<PendingPrompts>,
    /// The record that the file does not have yet.
    unsaved: Option<String>,
    /// Pending server->client `sudo` password requests (`srq-*`) waiting on a viewer response.
    sudo_requests: HashMap<String, PendingSudo>,
    /// Insertion order of open `sudo` requests for `open_requests` replay on `session.resume`.
    sudo_order: Vec<String>,
}

/// Sends a masked `sudo` password request to connected viewers of this session (`gateway/session_sudo_prompt.py`).
pub(super) struct GatewaySudoPrompt {
    pub(super) session: Arc<Session>,
    pub(super) cancel: CancellationToken,
}

impl SudoPrompt for GatewaySudoPrompt {
    fn password(&self, command: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        const SUDO_TIMEOUT: Duration = Duration::from_secs(120);
        const POLL: Duration = Duration::from_millis(250);
        // Hermes `_redact_approval_command` (`gateway/run.py`): always force secret redaction and
        // make hidden characters visible, plus mask any registered known secrets.
        let display = ferrmes_approval::redact_approval_display(command, true);
        let redacted = match &self.session.about.agent {
            Some(agent) => agent.known_secrets().redact(&display),
            None => display,
        };
        let request_id = format!("srq-{}", random_hex());
        let (tx, rx) = mpsc::channel();
        let sent = {
            let mut state = self.session.state();
            if state.watchers.is_empty() {
                tracing::warn!(
                    target: "gateway.session_sudo_prompt",
                    "sudo prompt for session {} not sent: no viewer is attached",
                    self.session.about.id
                );
                false
            } else {
                let recipients: Vec<SubscriptionId> = state
                    .watchers
                    .iter()
                    .map(|w| w.subscription.clone())
                    .collect();
                state.questions.sudo_requests.insert(
                    request_id.clone(),
                    PendingSudo {
                        tx,
                        command: redacted.clone(),
                        recipients,
                        declined: HashSet::new(),
                    },
                );
                state.questions.sudo_order.push(request_id.clone());
                let frame = json!({
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "method": "sudo",
                    "params": {
                        "session_id": self.session.about.id.to_string(),
                        "command": redacted,
                    }
                });
                self.session
                    .send_to_watchers(&mut state, Ok(frame.to_string()))
            }
        };
        if !sent {
            let mut state = self.session.state();
            state.questions.sudo_requests.remove(&request_id);
            state.questions.sudo_order.retain(|id| id != &request_id);
            return Ok(String::new());
        }
        let deadline = Instant::now() + SUDO_TIMEOUT;
        let (answer, cancel_reason) = loop {
            match rx.recv_timeout(POLL) {
                Ok(value) => break (value, "resolved"),
                Err(mpsc::RecvTimeoutError::Disconnected) => break (String::new(), "interrupted"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.cancel.is_cancelled() || self.session.state().running.is_none() {
                        break (String::new(), "interrupted");
                    }
                    if Instant::now() >= deadline {
                        break (String::new(), "timeout");
                    }
                }
            }
        };
        let mut state = self.session.state();
        state.questions.sudo_requests.remove(&request_id);
        state.questions.sudo_order.retain(|id| id != &request_id);
        self.session.publish(
            &mut state,
            None,
            "request.cancel",
            &json!({
                "id": request_id,
                "method": "sudo",
                "reason": cancel_reason,
            }),
        );
        Ok(answer)
    }
}

/// The tools of a turn can ask the clients of the chat for as long as this lives. Then nobody waits for an answer any
/// more.
pub(in crate::gateway) struct TakesQuestions {
    approvals: Arc<ApprovalState>,
    route: String,
}

impl Drop for TakesQuestions {
    fn drop(&mut self) {
        self.approvals.unregister_gateway_notify(&self.route);
    }
}

/// Where Hermes keeps the entries of the chats of a home in `gateway_routing`: `_routing_scope` in
/// `gateway/session_persistence.py`.
pub(in crate::gateway) fn scope_in(home: &Path) -> String {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    let folder = home.join("sessions");
    let folder = folder.canonicalize().unwrap_or(folder);
    folder.to_string_lossy().into_owned()
}

impl Session {
    /// The name of the chat for its permissions.
    pub(in crate::gateway) fn route(&self) -> String {
        self.chat_app().map_or_else(
            || format!("agent:main:local:dm:{}", self.about.id),
            |chat| chat.route.clone(),
        )
    }

    /// The part of `state.db` that has the route of the chat.
    pub(super) fn scope(&self) -> String {
        self.chat_app().map_or_else(
            || scope_in(&self.about.gateway.home),
            |chat| chat.scope.clone(),
        )
    }

    /// The last `/yolo` that the file has for the chat. It waits for the file.
    pub(super) fn saved_yolo(&self) -> Result<Option<bool>, StorageError> {
        let (route, scope) = (self.route(), self.scope());
        let saved = self.storage.read(move |reader| reader.yolo(&route, &scope));
        Handle::current().block_on(saved)
    }

    /// Whether the chat began with `--yolo`.
    pub(super) fn is_yolo_from_start(&self) -> bool {
        let agent = self.about.agent.as_ref();
        agent.is_some_and(|agent| agent.launch().is_yolo())
    }

    /// A chat without tools has no questions, so an empty state is as good.
    pub(in crate::gateway) fn approvals(&self) -> Arc<ApprovalState> {
        let agent = self.about.agent.as_ref();
        agent.map_or_else(Arc::default, |agent| Arc::clone(agent.approvals()))
    }

    /// Shows the questions of the running turn to the clients from now on.
    pub(super) async fn take_questions(self: &Arc<Self>) -> TakesQuestions {
        self.read_questions().await;
        let (approvals, route) = (self.approvals(), self.route());
        let (of_file, scope) = (route.clone(), self.scope());
        let yolo = move |reader: &Reader| reader.yolo(&of_file, &scope);
        let (yolo, launch_yolo) = match self.storage.read(yolo).await {
            Ok(saved) => (saved, self.is_yolo_from_start()),
            Err(problem) => {
                tracing::warn!(
                    target: "gateway.run",
                    "Could not read /yolo of the chat: {}",
                    problem.log_message()
                );
                (None, false)
            }
        };
        approvals.restore_gateway_yolo(&route, yolo, launch_yolo);
        let generation = self.state().generation;
        let (session, of_chat) = (Arc::clone(self), Arc::clone(&approvals));
        let ask: GatewayNotifyCb =
            Arc::new(move |request| session.ask_person(&of_chat, generation, &request));
        approvals.register_gateway_notify(&route, ask);
        TakesQuestions { approvals, route }
    }

    /// The questions that the file still knows. A record that nobody can read counts as an empty one.
    async fn read_questions(&self) {
        if self.state().questions.open.is_some() {
            return;
        }
        let id = self.about.saved_id.clone();
        let saved = self.storage.read(move |reader| reader.prompts(&id)).await;
        let saved = saved.unwrap_or_else(|problem| {
            tracing::warn!(
                target: "gateway.session_prompt_restore",
                "prompt ledger unavailable; the answer is arbitrated in memory only: {}",
                problem.log_message(),
            );
            None
        });
        let epoch = self.about.gateway.epoch.into();
        let id = self.about.id.to_string();
        let open = PendingPrompts::new(&id, &self.route(), epoch, saved.as_deref());
        self.state().questions.open.get_or_insert(open);
    }

    /// Still-waiting server->client requests (`open_requests`) for a viewer that joins or reconnects.
    pub(super) fn open_sudo_requests(&self, state: &State) -> Vec<Value> {
        let session_id = self.about.id.to_string();
        state
            .questions
            .sudo_order
            .iter()
            .filter_map(|id| {
                let pending = state.questions.sudo_requests.get(id)?;
                Some(json!({
                    "id": id,
                    "method": "sudo",
                    "params": {
                        "session_id": session_id,
                        "command": pending.command,
                    }
                }))
            })
            .collect()
    }

    /// Settles a pending server->client `sudo` password prompt (`srq-*`) if this session owns it.
    /// A decline error (`4404` or `-32601`) from one viewer leaves the prompt open until every
    /// recipient declines, matching Hermes `gateway/session_server_requests.py`.
    pub(in crate::gateway) fn answer_sudo(
        &self,
        outbox: &Outbox,
        request_id: &str,
        value: String,
        error_code: Option<i64>,
    ) -> bool {
        let mut state = self.state();
        let watcher_sub = state.watcher(outbox).map(|w| w.subscription.clone());
        let is_decline = error_code.is_some_and(|code| DECLINE_CODES.contains(&code));
        if is_decline {
            let Some(pending) = state.questions.sudo_requests.get_mut(request_id) else {
                return false;
            };
            let Some(sub) = watcher_sub else {
                return true;
            };
            pending.declined.insert(sub);
            let all_declined = pending
                .recipients
                .iter()
                .all(|r| pending.declined.contains(r));
            if !all_declined {
                return true;
            }
        }
        let pending = state.questions.sudo_requests.remove(request_id);
        state.questions.sudo_order.retain(|id| id != request_id);
        match pending {
            Some(pending) => {
                drop(pending.tx.send(value));
                true
            }
            None => false,
        }
    }

    /// Hermes also tries to send the question as a text, which the API server cannot (`_approval_notify_sync` in
    /// `gateway/run_turn_runner.py`).
    fn log_unsent(&self, request: &str) {
        const PROBLEM: &str = "API server uses HTTP request/response, not send()";
        tracing::warn!(target: "gateway.run", "Prompt send failed: {PROBLEM}");
        tracing::warn!(
            target: "gateway.run",
            "Exec approval text prompt send (success=False, outcome=failed, message_id=None, error={PROBLEM}, \
             request_id={request}, session={})",
            self.route(),
        );
    }

    /// Shows a question of the turn `generation`. It runs on a thread that can wait for the file.
    fn ask_person(
        self: &Arc<Self>,
        approvals: &ApprovalState,
        generation: Generation,
        request: &GatewayApprovalRequest,
    ) -> Result<(), String> {
        let mut request = request.clone();
        if let Some(agent) = &self.about.agent {
            request.command = agent.known_secrets().redact(&request.command);
            request.description = agent.known_secrets().redact(&request.description);
        }
        let request = &request;
        let is_local = !self.is_of_a_chat_app();
        {
            let mut state = self.state();
            let runs = state.running_generation() == Some(generation.into());
            let place = state.place();
            let open = state.questions.open.as_mut().filter(|_| runs);
            let open = open.ok_or("stale_generation")?;
            let update = open.register(generation.into(), request, is_local, now());
            self.show_change(&mut state, place, update);
        }
        let runtime = Handle::current();
        runtime.block_on(self.save_questions());
        let (session, id) = (Arc::clone(self), request.request_id.clone());
        let end = move |_: &str| {
            {
                let questions = &mut session.state().questions;
                let record = questions.open.as_mut().and_then(|open| open.settle(&id));
                questions.unsaved = record.or(questions.unsaved.take());
            }
            runtime.block_on(session.save_questions());
        };
        approvals.observe_gateway_settle(&self.route(), &request.request_id, Box::new(end));
        if self.is_observed() {
            self.log_unsent(&request.request_id);
        }
        Ok(())
    }

    /// Gives the answer of a client to the tool that waits for it (`approval.respond`).
    pub(in crate::gateway) async fn respond(
        self: &Arc<Self>,
        outbox: &Outbox,
        answer: PromptAnswer<'_>,
    ) -> Answer {
        if !self.is_watched_by(outbox) {
            return Err(Refusal::NotWatching);
        }
        self.respond_as_owner(answer).await
    }

    /// The same for a program whose right to answer the gateway checked itself.
    pub(in crate::gateway) async fn respond_as_owner(
        self: &Arc<Self>,
        answer: PromptAnswer<'_>,
    ) -> Answer {
        self.read_questions().await;
        let result = {
            let mut state = self.state();
            let (running, place) = (state.running_generation(), state.place());
            let open = state.questions.open.as_mut().ok_or(Refusal::Unavailable)?;
            let (result, update) = open.respond(&self.approvals(), answer, running, now());
            self.show_change(&mut state, place, update);
            result
        };
        self.save_questions().await;
        Ok(to_raw_value(&result?)?)
    }

    /// The questions that are open now. Those that nobody waits for any more end.
    /// `place` is the place of the message of the turn that has them.
    pub(super) fn open_questions(&self, state: &mut State, place: Option<usize>) -> Vec<Value> {
        let running = state.running_generation();
        let Some(open) = &mut state.questions.open else {
            return Vec::new();
        };
        let (questions, update) = open.snapshot(&self.approvals(), running, now());
        self.show_change(state, place, update);
        questions
    }

    fn show_change(&self, state: &mut State, place: Option<usize>, update: PromptUpdate) {
        for (kind, payload) in update.events {
            self.observe(|| Observed::Question {
                kind,
                payload: payload.clone(),
            });
            self.publish(state, place, kind, &payload);
        }
        if update.ledger.is_some() {
            state.questions.unsaved = update.ledger;
        }
    }

    async fn save_questions(self: &Arc<Self>) {
        if self.state().questions.unsaved.is_none() {
            return;
        }
        let session = Arc::clone(self);
        let saved = self.storage.write(move |store| {
            // Two changes can come before one write, so the newest record is the one to save.
            let record = session.state().questions.unsaved.take();
            record.map_or(Ok(()), |record| {
                store.save_prompts(&session.about.saved_id, &record)
            })
        });
        saved.await.unwrap_or_else(|problem| warn_unsaved(&problem));
    }
}

impl State {
    fn running_generation(&self) -> Option<i64> {
        self.running.as_ref().map(|_| self.generation.into())
    }

    /// The place of the message of the running turn.
    pub(super) fn place(&self) -> Option<usize> {
        self.running.as_ref().map(|running| running.admission)
    }
}

/// The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
pub(in crate::gateway) fn warn_unsaved(problem: &StorageError) {
    tracing::warn!(
        target: "gateway.session_prompt_restore",
        "prompt ledger write failed; the live prompt keeps its in-memory waiter: {}",
        problem.log_message(),
    );
}

fn now() -> f64 {
    Timestamp::now().as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::rpc::tests::opened_chat;

    #[tokio::test]
    async fn sudo_prompt_decline_replay_resolve_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let (_gw, _client1, session) = opened_chat(dir.path()).await;
        let outbox1 = Outbox::default();
        let _ = session.watch(&outbox1).await.unwrap();
        let outbox2 = Outbox::default();
        let _ = session.watch(&outbox2).await.unwrap();
        let cancel = CancellationToken::new();
        let prompt = GatewaySudoPrompt {
            session: Arc::clone(&session),
            cancel: cancel.clone(),
        };
        let worker = std::thread::spawn(move || prompt.password("sudo true").unwrap());

        // Wait until the sudo request frame arrives at outbox1.
        let req_id: String = loop {
            let frames = outbox1.take().await;
            if let Some(id) = frames.iter().find_map(|f| {
                let v: Value = serde_json::from_str(&f.text).ok()?;
                (v.get("method").and_then(Value::as_str) == Some("sudo"))
                    .then(|| v.get("id")?.as_str().map(str::to_owned))
                    .flatten()
            }) {
                break id;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };

        // Late-joining viewer sees the pending sudo prompt in open_requests on session.resume.
        let outbox3 = Outbox::default();
        let resumed = session.watch(&outbox3).await.unwrap();
        let resumed_json: Value = serde_json::from_str(resumed.get()).unwrap();
        let open = resumed_json["open_requests"].as_array().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0]["id"], req_id);
        assert_eq!(open[0]["method"], "sudo");

        // Decline (4404) from outbox1 does NOT settle while outbox2 is still a recipient.
        assert!(session.answer_sudo(&outbox1, &req_id, String::new(), Some(4404)));
        assert!(!worker.is_finished());

        // Answering from outbox2 resolves the prompt and broadcasts request.cancel (resolved).
        assert!(session.answer_sudo(&outbox2, &req_id, "hunter2".to_owned(), None));
        let answer = worker.join().unwrap();
        assert_eq!(answer, "hunter2");
        let frames = outbox1.take().await;
        let has_cancel = frames.iter().any(|f| {
            let v: Value = serde_json::from_str(&f.text).unwrap_or(Value::Null);
            v["params"]["type"] == "request.cancel"
                && v["params"]["payload"]["id"] == req_id
                && v["params"]["payload"]["reason"] == "resolved"
        });
        assert!(has_cancel, "expected request.cancel resolved");
        assert!(
            !frames.iter().any(|f| f.text.contains("hunter2")),
            "password must never ride the event stream"
        );

        // Cancelling the turn's token immediately interrupts a pending sudo prompt even without clearing running.
        let cancel2 = CancellationToken::new();
        let prompt2 = GatewaySudoPrompt {
            session: Arc::clone(&session),
            cancel: cancel2.clone(),
        };
        let worker2 = std::thread::spawn(move || prompt2.password("sudo id").unwrap());
        let req_id2: String = loop {
            let frames = outbox1.take().await;
            if let Some(id) = frames.iter().find_map(|f| {
                let v: Value = serde_json::from_str(&f.text).ok()?;
                (v.get("method").and_then(Value::as_str) == Some("sudo"))
                    .then(|| v.get("id")?.as_str().map(str::to_owned))
                    .flatten()
            }) {
                break id;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        cancel2.cancel();
        let answer2 = worker2.join().unwrap();
        assert_eq!(answer2, "");
        let frames2 = outbox1.take().await;
        let has_interrupted = frames2.iter().any(|f| {
            let v: Value = serde_json::from_str(&f.text).unwrap_or(Value::Null);
            v["params"]["type"] == "request.cancel"
                && v["params"]["payload"]["id"] == req_id2
                && v["params"]["payload"]["reason"] == "interrupted"
        });
        assert!(has_interrupted, "expected request.cancel interrupted");
    }

    #[tokio::test]
    async fn sudo_prompt_display_redacts_keys_with_redact_off_and_reveals_hidden_chars() {
        let dir = tempfile::tempdir().unwrap();
        let (_gw, _client, session) = opened_chat(dir.path()).await;
        let outbox = Outbox::default();
        let _ = session.watch(&outbox).await.unwrap();
        let cancel = CancellationToken::new();
        let prompt = GatewaySudoPrompt {
            session: Arc::clone(&session),
            cancel: cancel.clone(),
        };
        let cmd = "sudo curl -H 'Authorization: Bearer sk-ant-api03-1234567890abcdef1234567890abcdef' https://example.com/\u{200b}x";
        let worker = std::thread::spawn(move || prompt.password(cmd).unwrap());
        let shown: String = loop {
            let frames = outbox.take().await;
            if let Some(c) = frames.iter().find_map(|f| {
                let v: Value = serde_json::from_str(&f.text).ok()?;
                (v.get("method").and_then(Value::as_str) == Some("sudo"))
                    .then(|| v["params"]["command"].as_str().map(str::to_owned))
                    .flatten()
            }) {
                break c;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        cancel.cancel();
        let _ = worker.join().unwrap();
        assert!(
            !shown.contains("1234567890abcdef1234567890abcdef"),
            "key must be redacted in sudo prompt: {shown}"
        );
        assert!(
            !shown.contains('\u{200b}') && shown.contains(r"\u200b"),
            "hidden char must be made visible in sudo prompt: {shown}"
        );
    }
}
