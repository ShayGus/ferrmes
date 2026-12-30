//! How a tool asks for permission, and how the executor counts the time that a person needs for the answer.
//!
//! Ported from Hermes Agent v1.0.8 `approval/gate.py`, `approval/human_wait.py` and the authorization gate of
//! `agent/tool_executor.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{sync::Mutex as AsyncMutex, time::Instant};
use tracing::warn;

use crate::{context::CallIds, traits::BoxFuture};

/// `agent.deadline.MAX_SAFE_TIMEOUT_S`: Windows counts a wait in milliseconds of 32 bits, other systems get one year.
pub const MAX_SAFE_TIMEOUT: Duration = if cfg!(windows) {
    Duration::from_millis(0xFFFF_FFFF - 1000)
} else {
    Duration::from_hours(24 * 365)
};
/// `HUMAN_WAIT_MARGIN_S`: how much longer than `approvals.timeout` one question may count as human time.
pub const HUMAN_WAIT_MARGIN: Duration = Duration::from_secs(60);
/// The default of `approvals.timeout`.
pub const DEFAULT_APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);

/// Kind of sensitive operation requesting approval through [`ApprovalGate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalKind {
    /// A shell command that a detection rule marks as dangerous.
    DangerousCommand {
        /// In the form of [`ferrmes_types::python_text`], because a command of a model can have half of a surrogate pair.
        command: String,
        workdir: Option<PathBuf>,
        pattern_keys: Vec<String>,
        description: String,
    },
    /// Python code of `execute_code`. It can do everything that a command can.
    ExecuteCode { code: String, description: String },
    /// Write or patch to a sensitive file, such as `.env`, credentials or SSH keys.
    SensitiveWrite { path: PathBuf, reason: String },
    /// Write to a file that only the user may change, such as the instructions of the project or the configuration.
    ProtectedWrite { path: PathBuf, reason: String },
    /// A change of the memory or of a skill. With `write_approval` on it waits until the user accepts it.
    StagedWrite {
        subsystem: String,
        summary: String,
        details: Value,
    },
    /// Each other action, for example one that a plugin reserves for the user.
    Action {
        rule_key: String,
        description: String,
        details: Value,
    },
}

/// Structured approval request passed to an [`ApprovalGate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub call_ids: CallIds,
    pub tool_name: String,
    pub kind: ApprovalKind,
    pub args: Value,
}

impl ApprovalRequest {
    /// The words that Hermes puts into its answers for the reason of the question.
    #[must_use]
    pub fn description(&self) -> &str {
        match &self.kind {
            ApprovalKind::DangerousCommand { description, .. }
            | ApprovalKind::ExecuteCode { description, .. }
            | ApprovalKind::Action { description, .. } => description,
            ApprovalKind::SensitiveWrite { reason, .. }
            | ApprovalKind::ProtectedWrite { reason, .. } => reason,
            ApprovalKind::StagedWrite { summary, .. } => summary,
        }
    }
}

/// How long a permission holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalScope {
    Once,
    Session,
    Always,
}

/// Who or what gave a permission. The tool tells the model, so a permission from a rule never reads as a word of the
/// user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalSource {
    /// No rule asked for a permission.
    NotNeeded,
    /// The user answered this question.
    User(ApprovalScope),
    /// The guard model of `approvals.mode: smart` found no danger.
    Smart,
    /// Earlier answers of the user cover the action.
    Earlier(Vec<EarlierApproval>),
}

/// An earlier answer that covers an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierApproval {
    pub pattern_key: String,
    pub description: String,
    pub scope: ApprovalScope,
    /// The entry of `command_allowlist` in `config.yaml`, if such an entry covers the action. A tool names it to the
    /// model in place of `scope`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// Why an action must not run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Denial {
    /// The text for the model. The texts of Hermes start with `BLOCKED`.
    pub message: String,
    /// One sentence for the person. A surface shows it in place of `message`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_summary: Option<String>,
    /// `denied`, `timeout`, `notify_failed`, `cancelled` or `blocked`. `None` if nobody was asked. A write to a file
    /// with instructions for agents has `cancelled` only when something took the question back, and `unanswered` when
    /// the terminal could not show it or got no answer. A command has `transport_unavailable` when the settings select
    /// a way to ask that is not there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The words of the user after `/deny`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// A floor that no permission opens.
    #[serde(default)]
    pub hardline: bool,
    /// A rule in `approvals.deny`.
    #[serde(default)]
    pub user_rule: bool,
    /// The guard model of `approvals.mode: smart` said no.
    #[serde(default)]
    pub smart: bool,
}

impl Denial {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }
}

/// Outcome returned by an [`ApprovalGate`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow(ApprovalSource),
    /// The change is stored for the user, who can accept it later. The tool must not make it now and reports `message`.
    Stage {
        message: String,
    },
    Deny(Box<Denial>),
}

impl ApprovalDecision {
    /// True when the action may run now.
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow(_))
    }
}

/// What a tool asks before a dangerous command, a sensitive write or code of the model.
pub trait ApprovalGate: Send + Sync {
    /// Requests approval for a sensitive operation.
    fn check<'a>(&'a self, request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision>;

    /// The clock that the gate runs while a person thinks about a question. The executor adds this time to its
    /// deadlines, so a slow answer never ends a tool.
    fn human_wait(&self) -> Option<&HumanWaitClock> {
        None
    }
}

/// Approval gate that allows every request.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllowAllApprovalGate;

impl ApprovalGate for AllowAllApprovalGate {
    fn check<'a>(&'a self, _request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        Box::pin(async { ApprovalDecision::Allow(ApprovalSource::NotNeeded) })
    }
}

/// Fail-closed gate for a run without a person: it denies every request with the text that Hermes uses then.
#[derive(Clone, Copy, Debug, Default)]
pub struct DenyAllApprovalGate;

impl ApprovalGate for DenyAllApprovalGate {
    fn check<'a>(&'a self, request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        let description = request.description();
        let denial = Denial {
            description: Some(description.to_owned()),
            ..Denial::new(format!(
                "BLOCKED: approval required ({description}) but no interactive user or gateway is present to approve it."
            ))
        };
        Box::pin(async move { ApprovalDecision::Deny(Box::new(denial)) })
    }
}

/// The time that a person needed for questions of one chat.
///
/// Only open [windows](Self::window) count, and each one only up to `approvals.timeout` and a margin. So a question
/// that hangs cannot hold back the deadline of a tool forever.
#[derive(Debug)]
pub struct HumanWaitClock {
    ceiling: Duration,
    state: Mutex<HumanWait>,
}

#[derive(Debug, Default)]
struct HumanWait {
    open_windows: usize,
    opened_at: Option<Instant>,
    completed: Duration,
}

impl HumanWaitClock {
    /// `approval_timeout` is the value of `approvals.timeout`.
    #[must_use]
    pub fn new(approval_timeout: Duration) -> Self {
        Self {
            ceiling: approval_timeout
                .saturating_add(HUMAN_WAIT_MARGIN)
                .min(MAX_SAFE_TIMEOUT),
            state: Mutex::default(),
        }
    }

    /// The most that one window can count (`human_wait_ceiling`).
    #[must_use]
    pub const fn ceiling(&self) -> Duration {
        self.ceiling
    }

    /// Counts the time until the drop of the result. Open it only around the wait for a person. Windows at the same
    /// time count once.
    #[must_use]
    pub fn window(&self) -> HumanWaitWindow<'_> {
        let mut state = self.state();
        if state.open_windows == 0 {
            state.opened_at = Some(Instant::now());
        }
        state.open_windows += 1;
        HumanWaitWindow(self)
    }

    /// All human time so far, with that of an open window (`human_wait_seconds`).
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        let state = self.state();
        state.completed + self.clamped(state.opened_at)
    }

    fn clamped(&self, opened_at: Option<Instant>) -> Duration {
        opened_at.map_or(Duration::ZERO, |at| at.elapsed().min(self.ceiling))
    }

    fn state(&self) -> MutexGuard<'_, HumanWait> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for HumanWaitClock {
    fn default() -> Self {
        Self::new(DEFAULT_APPROVAL_TIMEOUT)
    }
}

/// An open question to a person. See [`HumanWaitClock::window`].
#[derive(Debug)]
pub struct HumanWaitWindow<'a>(&'a HumanWaitClock);

impl Drop for HumanWaitWindow<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.open_windows = state.open_windows.saturating_sub(1);
        if state.open_windows == 0 {
            let opened_at = state.opened_at.take();
            state.completed += self.0.clamped(opened_at);
        }
    }
}

/// Lets the tools of a parallel batch ask one after the other, so that questions do not mix on the screen
/// (`_ConcurrentToolAuthorizationGate`).
#[derive(Clone, Debug, Default)]
pub struct AuthorizationGate(Arc<AsyncMutex<()>>);

impl AuthorizationGate {
    /// Runs `question` when no other one runs. It waits at most `ceiling` for its turn: mixed questions are better than
    /// a batch that hangs behind one lost client.
    pub async fn run<T>(&self, ceiling: Duration, question: impl Future<Output = T>) -> T {
        let turn = tokio::time::timeout(ceiling, self.0.lock()).await;
        if turn.is_err() {
            warn!(target: "agent.tool_executor",
                "authorization gate lock not acquired after {:.1}s (holder wedged in a pre_tool_call plugin or \
                 approval round-trip?); running prompt unserialized",
                ceiling.as_secs_f64()
            );
        }
        question.await
    }
}

/// The gate of a parallel batch: questions of plugins come [one after the other](AuthorizationGate). The other kinds
/// have a queue of their own in the gate behind it.
#[derive(Clone)]
pub struct SerialApprovals {
    gate: Arc<dyn ApprovalGate>,
    turns: AuthorizationGate,
}

impl SerialApprovals {
    #[must_use]
    pub fn new(gate: Arc<dyn ApprovalGate>) -> Self {
        Self {
            gate,
            turns: AuthorizationGate::default(),
        }
    }
}

impl ApprovalGate for SerialApprovals {
    fn check<'a>(&'a self, request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        let question = self.gate.check(request);
        if !matches!(request.kind, ApprovalKind::Action { .. }) {
            return question;
        }
        let ceiling = self.human_wait().map_or_else(
            || HumanWaitClock::default().ceiling(),
            HumanWaitClock::ceiling,
        );
        Box::pin(self.turns.run(ceiling, question))
    }

    fn human_wait(&self) -> Option<&HumanWaitClock> {
        self.gate.human_wait()
    }
}
