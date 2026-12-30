//! The questions about permissions that the turns of a chat ask a person.
//!
//! Hermes: `gateway/session_pending_controls.py` and `gateway/session_prompt_restore.py`.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use ferrmes_approval::{
    ApprovalState, GatewayApprovalRequest, GatewayNotifyCb, PendingPrompts, PromptAnswer,
    PromptUpdate,
};
use ferrmes_redact::Options as RedactOptions;
use ferrmes_storage::Reader;
use ferrmes_terminal_tool::SudoPrompt;
use ferrmes_types::Timestamp;
use serde_json::{Value, json, value::to_raw_value};
use tokio::runtime::Handle;

use super::{Session, State};
use crate::gateway::{
    ids::{Generation, random_hex},
    outbox::Outbox,
    rpc::{Answer, Refusal},
    storage::StorageError,
};

/// The questions of one chat.
#[derive(Default)]
pub(super) struct Questions {
    /// Nothing until the record came from the file.
    open: Option<PendingPrompts>,
    /// The record that the file does not have yet.
    unsaved: Option<String>,
    /// Pending server->client `sudo` password requests (`srq-*`) waiting on a viewer response.
    sudo_requests: HashMap<String, mpsc::Sender<String>>,
}

/// Sends a masked `sudo` password request to connected viewers of this session (`gateway/session_sudo_prompt.py`).
pub(super) struct GatewaySudoPrompt {
    pub(super) session: Arc<Session>,
}

impl SudoPrompt for GatewaySudoPrompt {
    fn password(&self, command: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        const SUDO_TIMEOUT: Duration = Duration::from_secs(120);
        const POLL: Duration = Duration::from_millis(250);
        let redacted = match &self.session.about.agent {
            Some(agent) => {
                let first = agent.without_keys(command);
                agent.known_secrets().redact(&first)
            }
            None => ferrmes_redact::Redactor::new(true).redact(command, RedactOptions::default()),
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
                state.questions.sudo_requests.insert(request_id.clone(), tx);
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
            self.session
                .state()
                .questions
                .sudo_requests
                .remove(&request_id);
            return Ok(String::new());
        }
        let deadline = Instant::now() + SUDO_TIMEOUT;
        let answer = loop {
            match rx.recv_timeout(POLL) {
                Ok(value) => break value,
                Err(mpsc::RecvTimeoutError::Disconnected) => break String::new(),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline || self.session.state().running.is_none() {
                        break String::new();
                    }
                }
            }
        };
        self.session
            .state()
            .questions
            .sudo_requests
            .remove(&request_id);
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
pub(super) fn scope_in(home: &Path) -> String {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    let folder = home.join("sessions");
    let folder = folder.canonicalize().unwrap_or(folder);
    folder.to_string_lossy().into_owned()
}

impl Session {
    /// The name of the chat for its permissions.
    pub(in crate::gateway) fn route(&self) -> String {
        format!("agent:main:local:dm:{}", self.about.id)
    }

    /// The last `/yolo` that the file has for the chat. It waits for the file.
    pub(super) fn saved_yolo(&self) -> Result<Option<bool>, StorageError> {
        let (route, home) = (self.route(), self.about.gateway.home.clone());
        let saved = self
            .storage
            .read(move |reader| reader.yolo(&route, &scope_in(&home)));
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
        let (of_file, home) = (route.clone(), self.about.gateway.home.clone());
        let yolo = move |reader: &Reader| reader.yolo(&of_file, &scope_in(&home));
        let (yolo, launch_yolo) = match self.storage.read(yolo).await {
            Ok(saved) => (saved, self.is_yolo_from_start()),
            Err(problem) => {
                tracing::warn!(target: "gateway.run", "Could not read /yolo of the chat: {problem}");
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
                "prompt ledger unavailable; the answer is arbitrated in memory only: {problem}"
            );
            None
        });
        let epoch = self.about.gateway.epoch.into();
        let id = self.about.id.to_string();
        let open = PendingPrompts::new(&id, &self.route(), epoch, saved.as_deref());
        self.state().questions.open.get_or_insert(open);
    }

    /// Shows a question of the turn `generation`. It runs on a thread that can wait for the file.
    /// Settles a pending server->client `sudo` password prompt (`srq-*`) if this session owns it.
    pub(in crate::gateway) fn answer_sudo(&self, request_id: &str, value: String) -> bool {
        let sender = self.state().questions.sudo_requests.remove(request_id);
        match sender {
            Some(tx) => {
                let _ = tx.send(value);
                true
            }
            None => false,
        }
    }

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
        {
            let mut state = self.state();
            let runs = state.running_generation() == Some(generation.into());
            let place = state.place();
            let open = state.questions.open.as_mut().filter(|_| runs);
            let open = open.ok_or("stale_generation")?;
            let update = open.register(generation.into(), request, true, now());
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
        "prompt ledger write failed; the live prompt keeps its in-memory waiter: {problem}"
    );
}

fn now() -> f64 {
    Timestamp::now().as_secs_f64()
}
