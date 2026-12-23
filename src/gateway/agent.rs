//! The agent: it answers a message with the help of a model and of tools.
//!
//! The gateway has the connections, the waiting messages and the results. The agent has the model, the tools and
//! the settings that belong to them. This file is the only place where the two meet, so that another agent can
//! take the place of this one. Today it is the agent of the installed Hermes: `agent/host.py` runs in the Python
//! of Hermes, and the two sides send each other lines of JSON.

mod launch;

use std::{
    collections::HashMap,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

use super::{
    ids::{AdmissionId, Epoch, Generation, InstanceId, ProfileId, SessionId, SubscriptionId},
    rules::{PIECES, PYTHON, Rules},
    store::chats::NewChat,
};
use launch::LaunchError;

#[derive(Debug, thiserror::Error)]
pub(super) enum AgentError {
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error("the agent ended")]
    Ended,
    #[error("the agent has a problem: {0}")]
    Failed(String),
    /// The agent understands the request, and says no.
    #[error("{message}")]
    Refused { message: String, data: Value },
    #[error("the agent and the gateway do not understand each other")]
    Json(#[from] serde_json::Error),
}

/// One connection of a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct ClientId(u64);

impl ClientId {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// What the agent says without a question.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum News {
    /// Something for all clients that watch the chat.
    Event(SessionId, AgentEvent),
    /// A message for one client.
    Frame(ClientId, Box<RawValue>),
    /// The questions that wait for a client now, such as the one for a password.
    Asks(SessionId, Vec<Value>),
    /// A client gets a new chat. The gateway saves it, and then calls [`Agent::saved`] with the number. The text
    /// is the kind of the command that made the chat.
    New(u64, Box<NewChat>, Option<String>),
    /// The waiting messages of the chat changed in the database. They can be held until the person sends a new
    /// one.
    Queue(SessionId, bool),
    /// The chat can have a message that must run now.
    Work(SessionId),
    /// The chat is deleted, or nobody uses it.
    Gone(SessionId),
    /// The agent broke. A new one starts with the next request, but it does not know the clients and their
    /// open questions.
    #[serde(skip)]
    Broke,
}

#[derive(Debug, Deserialize)]
pub(super) struct AgentEvent {
    pub(super) r#type: String,
    pub(super) payload: Box<RawValue>,
    /// The turn that made the event.
    pub(super) admission_id: Option<AdmissionId>,
    pub(super) execution_generation: Option<Generation>,
}

/// How a turn ended.
#[derive(Debug, Deserialize)]
pub(super) struct TurnEnd {
    pub(super) outcome: String,
    /// What the database keeps.
    pub(super) result: Value,
    /// What the clients get.
    pub(super) complete: Value,
    /// Why the gateway ended the turn. The chat shows it.
    pub(super) notice: Option<String>,
    /// The data for a picture of the problem in a client.
    pub(super) card: Option<Value>,
    /// Whether the agent worked on the turn. If not, the gateway answered itself.
    #[serde(skip, default = "yes")]
    pub(super) is_from_the_agent: bool,
}

fn yes() -> bool {
    true
}

impl TurnEnd {
    /// The operator wants no new turns for now.
    pub(super) fn while_the_gateway_runs_dry(message: &AdmissionId) -> Self {
        // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
        const TEXT: &str = "⏳ This agent is draining for a maintenance action and isn't accepting new turns right now. \
     It'll be back in a moment — please resend shortly.";
        Self::by_the_gateway(message, TEXT, ["completed", "complete"], &Value::Null)
    }

    /// The agent does not start, so the message has no answer.
    pub(super) fn without_an_agent(message: &AdmissionId, problem: &str) -> Self {
        Self::by_the_gateway(message, problem, ["failed", "error"], &json!(problem))
    }

    fn by_the_gateway(
        message: &AdmissionId,
        text: &str,
        [outcome, status]: [&str; 2],
        error: &Value,
    ) -> Self {
        let mut result =
            json!({"_messages_are_turn_suffix": true, "final_response": text, "messages": []});
        if !error.is_null() {
            result["failed"] = true.into();
            result["error"] = error.clone();
        }
        Self {
            outcome: outcome.to_owned(),
            result: json!({"result": result, "usage": {}}),
            complete: json!({
                "text": text, "content": text, "admission_id": message, "outcome": outcome, "status": status,
            }),
            notice: None,
            card: None,
            is_from_the_agent: false,
        }
    }
}

/// Who asks for the work of the agent.
pub(super) struct Home {
    pub(super) path: PathBuf,
    pub(super) profile: ProfileId,
    pub(super) instance: InstanceId,
    pub(super) epoch: Epoch,
}

type Listener = Box<dyn Fn(News) + Send + Sync>;

pub(super) struct Agent {
    home: Home,
    listener: Arc<OnceLock<Listener>>,
    /// The program that runs. It starts with the first request that needs it.
    program: Mutex<Option<Program>>,
}

/// The agent program from its start to its end.
struct Program {
    requests: mpsc::UnboundedSender<String>,
    answers: Arc<Answers>,
    /// Runs until the end of the program.
    end: JoinHandle<()>,
}

/// Who waits for the answer to which request. It is `None` after the end of the program.
type Answers = Mutex<Option<HashMap<u64, oneshot::Sender<Reply>>>>;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reply {
    Ok(Box<RawValue>),
    Refused { message: String, data: Value },
    Failed(String),
}

/// A line of the program.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    /// The program can work. The number is the time of its start in seconds.
    Ready(f64),
    Answer(u64, Reply),
    News(News),
    /// A function of Hermes that Rust has, see `rules/rules.py`.
    Rule(Box<RawValue>),
}

impl Agent {
    pub(super) fn new(home: Home) -> Self {
        Self {
            home,
            listener: Arc::default(),
            program: Mutex::default(),
        }
    }

    /// Sets who gets the news. The call must come before the first request.
    pub(super) fn listen(&self, listener: impl Fn(News) + Send + Sync + 'static) {
        if self.listener.set(Box::new(listener)).is_err() {
            tracing::error!("the agent has a listener already");
        }
    }

    /// Does what must be done between two turns. Returns whether the next message of the chat can run now.
    pub(super) async fn prepare(&self, chat: &SessionId) -> Result<bool, AgentError> {
        let ready = self.ask("prepare", &json!({"chat": chat})).await?;
        Ok(serde_json::from_str(ready.get())?)
    }

    /// Runs a message that the gateway took from the queue. `watchers` are the clients that watch the chat.
    ///
    /// The request is on its way when this returns.
    pub(super) fn turn(
        &self,
        chat: &SessionId,
        message: &AdmissionId,
        watchers: &[(ClientId, SubscriptionId)],
    ) -> impl Future<Output = Result<TurnEnd, AgentError>> + use<> {
        let turn = json!({"chat": chat, "message": message, "clients": watchers});
        let end = self.ask("turn", &turn);
        async move { Ok(serde_json::from_str(end.await?.get())?) }
    }

    /// The gateway wrote the end of the turn into the database.
    pub(super) async fn settled(
        &self,
        chat: &SessionId,
        message: &AdmissionId,
    ) -> Result<(), AgentError> {
        self.ask("settled", &json!({"chat": chat, "message": message}))
            .await?;
        Ok(())
    }

    /// Stops all turns, because the gateway stops. The clients see the reason.
    pub(super) fn stop(&self, restarts: bool) {
        self.tell("stop", &json!({"restarts": restarts}));
    }

    /// Lets the program end. It stops the tools that still run.
    pub(super) async fn close(&self) {
        let Some(Program { requests, end, .. }) = self.program().take() else {
            return;
        };
        drop(requests);
        if let Err(error) = end.await {
            tracing::error!(%error, "nobody knows how the agent ended");
        }
    }

    /// Answers a request of a client, for example the one that opens a chat. The answer is a whole answer of
    /// JSON-RPC. It is `null` when the client gets the answer later as a [`News::Frame`].
    pub(super) async fn call(
        &self,
        client: ClientId,
        frame: &impl Serialize,
    ) -> Result<Box<RawValue>, AgentError> {
        #[derive(Serialize)]
        struct Call<'a, F> {
            client: ClientId,
            frame: &'a F,
        }
        self.ask("call", &Call { client, frame }).await
    }

    /// The gateway saved a new chat, or it refused. The number is the one of [`News::New`].
    pub(super) fn saved(&self, number: u64, answer: &Value) {
        self.tell("saved", &json!({"number": number, "answer": answer}));
    }

    /// The client closed its connection.
    pub(super) fn end(&self, client: ClientId) {
        self.tell("end", &json!({"client": client}));
    }

    /// Sends a request that has no answer. A program that does not run has nothing to do with it.
    fn tell(&self, work: &str, parameters: &Value) {
        let line = json!([0, work, parameters]).to_string();
        if let Some(program) = &*self.program() {
            program.requests.send(line).ok();
        }
    }

    /// Sends a request. The future waits only for the answer.
    fn ask<P: Serialize>(
        &self,
        work: &str,
        parameters: &P,
    ) -> impl Future<Output = Result<Box<RawValue>, AgentError>> + use<P> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        let sent = serde_json::to_string(&(number, work, parameters))
            .map_err(AgentError::from)
            .and_then(|line| {
                self.with_program(|program| {
                    if let Some(answers) = &mut *lock(&program.answers) {
                        answers.insert(number, reply);
                        program.requests.send(line).ok();
                    }
                })
            });
        async move {
            sent?;
            match answer.await.map_err(|_| AgentError::Ended)? {
                Reply::Ok(answer) => Ok(answer),
                Reply::Refused { message, data } => Err(AgentError::Refused { message, data }),
                Reply::Failed(problem) => Err(AgentError::Failed(problem)),
            }
        }
    }

    fn program(&self) -> MutexGuard<'_, Option<Program>> {
        lock(&self.program)
    }

    /// Gives the program that runs, or starts one.
    fn with_program<T>(&self, use_it: impl FnOnce(&Program) -> T) -> Result<T, AgentError> {
        let mut program = self.program();
        if let Some(running) = &*program
            && lock(&running.answers).is_some()
        {
            return Ok(use_it(running));
        }
        let started = Program::start(&self.home, Arc::clone(&self.listener))?;
        Ok(use_it(program.insert(started)))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Program {
    fn start(home: &Home, listener: Arc<OnceLock<Listener>>) -> Result<Self, AgentError> {
        let mut command = Command::from(launch::command()?);
        command
            .env("HERMES_HOME", &home.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Ctrl-C in a terminal goes to the gateway, and the gateway stops the turns.
            .process_group(0);
        let mut child = command.spawn().map_err(LaunchError::Start)?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(AgentError::Ended);
        };
        let (requests, lines) = mpsc::unbounded_channel();
        let answers = Arc::new(Mutex::new(Some(HashMap::new())));
        // The rules must not hold the pipe open, because the program ends when it closes.
        let to_program = requests.downgrade();
        let rules = Rules::new(PIECES, move |message| {
            if let Some(requests) = to_program.upgrade() {
                requests.send(json!([0, "rule", message]).to_string()).ok();
            }
        });
        let first = json!({
            "home": home.profile, "instance": home.instance, "epoch": home.epoch,
            "python": PYTHON, "rules": rules.table(),
        });
        tokio::spawn(write(input, first.to_string(), lines));
        let end = tokio::spawn(read(child, output, Arc::clone(&answers), listener, rules));
        Ok(Self {
            requests,
            answers,
            end,
        })
    }
}

/// Sends the requests. The program ends when the gateway closes its input.
async fn write(
    mut input: ChildStdin,
    first: String,
    mut lines: mpsc::UnboundedReceiver<String>,
) -> std::io::Result<()> {
    let mut next = Some(first);
    while let Some(mut line) = next {
        line.push('\n');
        input.write_all(line.as_bytes()).await?;
        next = lines.recv().await;
    }
    Ok(())
}

/// Takes the lines of the program in their order, until its end.
async fn read(
    mut child: Child,
    output: ChildStdout,
    answers: Arc<Answers>,
    listener: Arc<OnceLock<Listener>>,
    rules: Arc<Rules>,
) {
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        match serde_json::from_str(&line) {
            Ok(Line::Ready(seconds)) => tracing::info!(seconds, "the agent is ready"),
            Ok(Line::Answer(number, reply)) => {
                let waiting = lock(&answers)
                    .as_mut()
                    .and_then(|answers| answers.remove(&number));
                if let Some(waiting) = waiting {
                    waiting.send(reply).ok();
                } else if let Reply::Failed(problem) = reply {
                    tracing::warn!(problem, "the agent could not do what the gateway told it");
                }
            }
            Ok(Line::News(news)) => {
                if let Some(listener) = listener.get() {
                    listener(news);
                }
            }
            Ok(Line::Rule(message)) => rules.receive(&message),
            Err(error) => tracing::error!(%error, "the agent sent a line that is not known"),
        }
    }
    rules.end();
    // Who waits for an answer now learns that none comes.
    drop(lock(&answers).take());
    match child.wait().await {
        // It ends so only when the gateway closes its input.
        Ok(end) if end.success() => return,
        Ok(end) => tracing::error!(%end, "the agent broke"),
        Err(error) => tracing::error!(%error, "nobody knows how the agent ended"),
    }
    if let Some(listener) = listener.get() {
        listener(News::Broke);
    }
}
