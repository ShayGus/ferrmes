//! What a tool knows about its call and its chat.
//!
//! Ported from Hermes Agent v1.0.8 `tools/context.py` and `agent/interrupt_control.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

use ferrmes_redact::{KnownSecrets, Options as RedactOptions, Redactor};
use ferrmes_types::{Json, JsonObject};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::{
    approval::{ApprovalGate, DenyAllApprovalGate},
    events::{NoopEventSink, ToolEventSink},
    failed_edits::FailedEdits,
    json_fmt::{json_to_python_value, json_to_value},
    spillover::Archives,
    traits::ToolOutputLimits,
};

/// Identity fields carried across hooks, approval gates, events, and persistence for one tool call.
/// Matches `tools/context.py::CallIds`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallIds {
    pub task_id: Option<String>,
    pub session_id: Option<String>,
    pub tool_call_id: Option<String>,
    pub turn_id: Option<String>,
    pub api_request_id: Option<String>,
    /// The first chat of a chain of shortened chats.
    pub conversation_id: Option<String>,
}

impl CallIds {
    /// The ids of another call in the same turn.
    #[must_use]
    pub fn for_call(&self, tool_call_id: impl Into<String>) -> Self {
        Self {
            tool_call_id: Some(tool_call_id.into()),
            ..self.clone()
        }
    }

    /// Returns the effective task key (`task_id` or `"default"`), matching Hermes.
    #[must_use]
    pub fn effective_task_id(&self) -> &str {
        self.task_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("default")
    }

    /// The fields as a hook gets them: a missing one is an empty text (`hook_kwargs`).
    #[must_use]
    pub fn hook_fields(&self) -> [(&'static str, &str); 6] {
        [
            ("task_id", &self.task_id),
            ("session_id", &self.session_id),
            ("tool_call_id", &self.tool_call_id),
            ("turn_id", &self.turn_id),
            ("api_request_id", &self.api_request_id),
            ("conversation_id", &self.conversation_id),
        ]
        .map(|(name, id)| (name, id.as_deref().unwrap_or_default()))
    }
}

/// The folder of the chat. All contexts of a chat share it, so a `cd` in the terminal counts for the file tools too.
#[derive(Clone, Debug)]
pub struct WorkingDir(Arc<RwLock<PathBuf>>);

impl WorkingDir {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self(Arc::new(RwLock::new(path)))
    }

    #[must_use]
    pub fn get(&self) -> PathBuf {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn set(&self, path: PathBuf) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = path;
    }
}

/// A stop of the turn with its cause, or the end of one call at its deadline.
#[derive(Clone, Debug, Default)]
pub struct Interrupt {
    turn: CancellationToken,
    /// A child of `turn` in the context of a call; `None` for the turn itself.
    call: Option<CancellationToken>,
    /// The calls that go on after an earlier stop. `turn` stays stopped, so only this list brings them the next one.
    cleared: Arc<Mutex<Vec<CancellationToken>>>,
    reason: Arc<Mutex<Option<String>>>,
}

impl Interrupt {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stops all tools of the turn. `reason` goes to the model, so it must not have words of the user.
    pub fn stop(&self, reason: Option<&str>) {
        *self.reason.lock().unwrap_or_else(PoisonError::into_inner) = reason
            .filter(|reason| !reason.is_empty())
            .map(str::to_owned);
        self.turn.cancel();
        let mut cleared = self.cleared.lock().unwrap_or_else(PoisonError::into_inner);
        for call in cleared.drain(..) {
            call.cancel();
        }
    }

    /// For work that the user allowed after a stop: the stops until now do not count for it, but the next one does
    /// (`clear_current_thread_interrupt`).
    #[must_use]
    pub fn cleared(&self) -> Self {
        let mut cleared = self.clone();
        if self.is_stopped() {
            let call = CancellationToken::new();
            self.cleared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(call.clone());
            cleared.call = Some(call);
        }
        cleared
    }

    /// True if the turn stopped, or if this call is past its deadline.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.token().is_cancelled()
    }

    /// Ends when [`is_stopped`](Self::is_stopped) becomes true. A tool uses it in `tokio::select!`.
    pub async fn stopped(&self) {
        self.token().cancelled().await;
    }

    /// Stops when the call stops. For a library that takes a token.
    #[must_use]
    pub fn child_token(&self) -> CancellationToken {
        self.token().child_token()
    }

    fn token(&self) -> &CancellationToken {
        self.call.as_ref().unwrap_or(&self.turn)
    }

    pub(crate) fn for_call(&self) -> Self {
        Self {
            call: Some(self.child_token()),
            ..self.clone()
        }
    }

    /// Tells the tool of this call to end, including any token created by [`Self::cleared`]. The turn goes on.
    pub(crate) fn abandon_call(&self) {
        if let Some(call) = &self.call {
            call.cancel();
        }
        let mut cleared = self.cleared.lock().unwrap_or_else(PoisonError::into_inner);
        for call in cleared.drain(..) {
            call.cancel();
        }
    }

    #[must_use]
    pub fn reason(&self) -> Option<String> {
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The cause in the words for a call that did not run (`interrupt_skip_wording`).
    #[must_use]
    pub fn skip_wording(&self) -> String {
        /// `USER_INTERRUPT_REASONS`, each one also as a sentence.
        const BY_USER: [(&str, &str); 3] = [
            ("explicit stop requested", "Explicit stop requested"),
            ("user sent a new message", "User sent a new message"),
            ("user interrupt", "User interrupt"),
        ];
        let Some(reason) = self.reason() else {
            return "Turn interrupted".to_owned();
        };
        BY_USER
            .iter()
            .find(|(cause, _)| *cause == reason)
            .map_or_else(
                || format!("Turn aborted — {}", reason.replace('_', " ")),
                |(_, sentence)| (*sentence).to_owned(),
            )
    }

    /// The cause of a tool that had to stop while it ran.
    #[must_use]
    pub fn abandon_wording(&self) -> String {
        self.reason()
            .unwrap_or_else(|| "interrupt requested".to_owned())
    }
}

/// Asks running tools to go on in the background, so that a new message of the user does not wait for them.
///
/// Each running call can take a request once. A call that starts later never sees it.
#[derive(Clone, Debug, Default)]
pub struct YieldRequests {
    sent: Arc<AtomicU64>,
    /// How many of them this call saw.
    seen: Arc<AtomicU64>,
}

impl YieldRequests {
    /// Asks each call that runs now (`request_yield`).
    pub fn request(&self) {
        self.sent.fetch_add(1, Ordering::SeqCst);
    }

    /// Takes the request for this call; true if there was one (`consume_yield`).
    #[must_use]
    pub fn take(&self) -> bool {
        let sent = self.sent.load(Ordering::SeqCst);
        self.seen.swap(sent, Ordering::SeqCst) != sent
    }

    pub(crate) fn for_call(&self) -> Self {
        let sent = self.sent.load(Ordering::SeqCst);
        Self {
            sent: Arc::clone(&self.sent),
            seen: Arc::new(AtomicU64::new(sent)),
        }
    }
}

/// The setting `approvals.mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    #[default]
    Manual,
    /// A model looks at a command first.
    Smart,
    Off,
}

/// The model that reads the results of the tools.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveModel {
    pub provider: String,
    pub name: String,
    pub pictures: PictureSupport,
}

/// Where a model reads pictures. A result that it cannot read becomes its text before the chat has it, or the provider
/// would refuse each later request of the chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PictureSupport {
    /// Also for a model that nobody knows.
    #[default]
    Nowhere,
    /// The provider takes only a text as the result of a tool, or it refused a picture there earlier in this session.
    NotInResults,
    Everywhere,
}

/// Finds texts that attack the model, and gives their ids (`scan_for_threats` with the scope `context`).
pub type ThreatScan = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;

/// Finds the rules of the project that belong to a call, by the name of its tool and its arguments as the model wrote them.
/// The text goes behind the result of the call. It reads files, and it gives the rules of a folder only once.
pub type FolderRules = Arc<dyn Fn(&str, &JsonObject) -> Option<String> + Send + Sync>;

/// Runtime context passed into every [`ToolHandler::execute`](crate::traits::ToolHandler::execute) call.
#[derive(Clone)]
pub struct ToolContext {
    pub call_ids: CallIds,
    pub cwd: WorkingDir,
    pub hermes_home: PathBuf,
    /// Where the chat is, such as `cli` or `telegram`.
    pub platform: String,
    pub model: ActiveModel,
    pub approval_mode: ApprovalMode,
    pub user_task: Option<String>,
    pub enabled_tools: Vec<String>,
    pub output_limits: ToolOutputLimits,
    pub approval: Arc<dyn ApprovalGate>,
    pub events: Arc<dyn ToolEventSink>,
    pub redactor: Arc<Redactor>,
    /// The keys that this home got from a password manager. Every result of a tool loses them.
    pub secrets: Arc<KnownSecrets>,
    pub archives: Archives,
    /// Without it, no output of an untrusted source is reported as a risk.
    pub threat_scan: Option<ThreatScan>,
    /// Without it, the model gets no rules of the folders that its calls touch.
    pub folder_rules: Option<FolderRules>,
    pub failed_edits: FailedEdits,
    pub interrupt: Interrupt,
    pub yields: YieldRequests,
    /// The arguments of this call as the model wrote them. The ones that a handler gets have no half of a surrogate pair, no
    /// `NaN`, no infinity and no whole number above 64 bits, because `serde_json` cannot hold them.
    pub exact_args: Option<Arc<JsonObject>>,
}

impl std::fmt::Debug for ToolContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolContext")
            .field("call_ids", &self.call_ids)
            .field("cwd", &self.cwd)
            .field("hermes_home", &self.hermes_home)
            .field("platform", &self.platform)
            .field("model", &self.model)
            .field("approval_mode", &self.approval_mode)
            .field("user_task", &self.user_task)
            .field("enabled_tools", &self.enabled_tools)
            .field("output_limits", &self.output_limits)
            .field("interrupt", &self.interrupt)
            .finish_non_exhaustive()
    }
}

impl ToolContext {
    /// Builds a default local context for the given working directory and Hermes home,
    /// with redaction enabled and fail-closed approvals.
    #[must_use]
    pub fn new(cwd: PathBuf, hermes_home: PathBuf) -> Self {
        Self {
            call_ids: CallIds::default(),
            cwd: WorkingDir::new(cwd),
            archives: Archives::new(hermes_home.clone()),
            hermes_home,
            platform: "cli".to_owned(),
            model: ActiveModel::default(),
            approval_mode: ApprovalMode::default(),
            user_task: None,
            enabled_tools: Vec::new(),
            output_limits: ToolOutputLimits::default(),
            approval: Arc::new(DenyAllApprovalGate),
            events: Arc::new(NoopEventSink),
            redactor: Arc::new(Redactor::new(true)),
            secrets: Arc::new(KnownSecrets::new()),
            threat_scan: None,
            folder_rules: None,
            failed_edits: FailedEdits::default(),
            interrupt: Interrupt::new(),
            yields: YieldRequests::default(),
            exact_args: None,
        }
    }

    /// The context of one call of the turn.
    #[must_use]
    pub fn with_call_id(&self, tool_call_id: impl Into<String>) -> Self {
        Self {
            call_ids: self.call_ids.for_call(tool_call_id),
            interrupt: self.interrupt.for_call(),
            yields: self.yields.for_call(),
            ..self.clone()
        }
    }

    /// The argument `name` as the model wrote it. `value` is the one that the handler got: if a hook or a repair of its type
    /// changed it, that one counts and there is no other.
    #[must_use]
    pub fn exact_arg(&self, name: &str, value: &Value) -> Option<&Json> {
        self.exact_args
            .as_ref()?
            .get(name)
            .filter(|exact| json_to_value(exact) == *value)
    }

    /// The argument `name` as the model wrote it, with its texts in the form of [`ferrmes_types::python_text`]: they can
    /// have half of a surrogate pair. `value` is the one that the handler got.
    #[must_use]
    pub fn python_arg(&self, name: &str, value: &Value) -> Value {
        self.exact_arg(name, value).map_or_else(
            || json_to_python_value(&value.clone().into()),
            json_to_python_value,
        )
    }

    /// True if cancellation / `/stop` has been requested for this tool call.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.interrupt.is_stopped()
    }

    /// Effective task key (`task_id` or `"default"`).
    #[must_use]
    pub fn effective_task_id(&self) -> &str {
        self.call_ids.effective_task_id()
    }

    /// Hides keys in a text (`redact_sensitive_text`). The known ones are hidden also if the user turned the search
    /// off. The executor does not do this for a result, because it would change source code that a tool reads. A tool
    /// does it for its own output where Hermes does.
    #[must_use]
    pub fn redact(&self, text: &str, options: RedactOptions) -> String {
        self.redactor.redact(&self.secrets.redact(text), options)
    }

    /// For the text of an error that a tool puts into its answer: hides keys whatever the setting is, as the terminal
    /// tool of Hermes does (`_redact_terminal_error_text`).
    #[must_use]
    pub fn redact_error(&self, text: &str) -> String {
        let options = RedactOptions {
            always: true,
            ..RedactOptions::default()
        };
        self.redact(text, options)
    }
}
