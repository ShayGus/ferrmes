//! The gate between the tools and the person of a chat: each dangerous command and each write to a guarded file asks
//! here first, and runs only after a yes.
//!
//! Ported from Hermes Agent v1.0.8 `tools/terminal_tool.py`, `tools/terminal_tool_guards.py` and
//! `tools/builtin/files/guards.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_tools::{
    ApprovalDecision as Decision, ApprovalGate, ApprovalKind, ApprovalRequest, ApprovalScope,
    ApprovalSource, BoxFuture, Denial, DenyAllApprovalGate, EarlierApproval, HumanWaitClock,
    Interrupt,
};
use tracing::error;

use crate::{
    config::{ApprovalConfig, ApprovalContext},
    detection::{
        DetectionEnv, check_sudo_stdin_guard, detect_dangerous_command, detect_hardline_command,
        hardline_scan_incomplete,
    },
    file_safety::{InstructionRefusal, WRITE_CLASSES, WriteClass, ask_instruction_write},
    floors::{command_matches_permanent_allowlist, match_user_deny_rule},
    gate::{
        ApprovalDecision, ApprovalState, GuardParams, check_all_command_guards, deny_rules_for,
    },
    provenance::{PreApprovalEntry, PreApprovalScope},
    smart::SmartReviewer,
};

/// Reads the approval settings as the file of the profile has them now. The gate calls it for each question.
pub type ConfigReader = Arc<dyn Fn() -> ApprovalConfig + Send + Sync>;

/// What a [`ToolGate`] knows about its turn.
pub struct ToolGateParts {
    pub state: Arc<ApprovalState>,
    /// It runs on a thread that may wait. Only [`ToolGate::new`] calls it once at its own place.
    pub config: ConfigReader,
    /// Its `interrupt` must be the one of the tools of this turn: a stop ends the wait for a person.
    pub ctx: ApprovalContext,
    pub env: DetectionEnv,
    /// The model that answers for the person in `approvals.mode: smart`. Without it, that mode asks the person.
    pub reviewer: Option<Arc<dyn SmartReviewer>>,
    /// The terminal backend, as `local` or `docker`. Most rules do not count in a container that reaches nothing of this
    /// computer.
    pub env_type: String,
    pub has_host_access: bool,
    /// A long command that no permission opens is saved here, for the person to read.
    pub hermes_home: Option<PathBuf>,
}

/// The [`ApprovalGate`] for one turn of a chat.
pub struct ToolGate {
    guard: Arc<Guard>,
}

/// What the check on another thread needs.
struct Guard {
    parts: ToolGateParts,
    /// Why the rules flagged a command that the person or the guard model allowed. Another look at the command would not
    /// find it after a yes for the session.
    reasons: Mutex<HashMap<String, String>>,
}

/// The questions that this gate can ask.
enum Question {
    Command(String),
    /// A write to files with instructions for agents.
    Instructions {
        targets: String,
        description: String,
    },
    Write {
        class: WriteClass,
        targets: String,
    },
}

impl Question {
    /// Nothing for an action that no rule here knows. It must not run.
    fn read(kind: &ApprovalKind) -> Option<Self> {
        match kind {
            ApprovalKind::DangerousCommand { command, .. } => Some(Self::Command(command.clone())),
            ApprovalKind::ProtectedWrite { path, reason } => Some(Self::Instructions {
                targets: path.to_str()?.to_owned(),
                description: reason.clone(),
            }),
            ApprovalKind::SensitiveWrite { path, reason } => {
                let targets = path.to_str()?;
                // The kind of file decides which earlier "always" counts, so a guess is no option.
                let is_meant = |class: &WriteClass| class.description(targets) == *reason;
                Some(Self::Write {
                    class: WRITE_CLASSES.into_iter().find(is_meant)?,
                    targets: targets.to_owned(),
                })
            }
            ApprovalKind::ExecuteCode { .. }
            | ApprovalKind::StagedWrite { .. }
            | ApprovalKind::Action { .. } => None,
        }
    }
}

impl ToolGate {
    /// Reads the settings once, for the limit of the time that a person has.
    #[must_use]
    pub fn new(mut parts: ToolGateParts) -> Self {
        // `start_gateway` sets `HERMES_EXEC_ASK` for each turn. Without it, a turn that no person sees would run a
        // dangerous command.
        parts.ctx.exec_ask = true;
        let timeout = Duration::from_secs((parts.config)().timeout_seconds);
        parts.ctx.human_wait = Arc::new(HumanWaitClock::new(timeout));
        Self {
            guard: Arc::new(Guard {
                parts,
                reasons: Mutex::default(),
            }),
        }
    }

    /// Why the rules flagged a command that this gate allowed, in the words of the question. Nothing for a command that
    /// needed no question. The terminal tool tells it to the model.
    #[must_use]
    pub fn reason(&self, command: &str) -> Option<String> {
        let reasons = self.guard.reasons.lock();
        let reasons = reasons.unwrap_or_else(PoisonError::into_inner);
        reasons.get(command).cloned()
    }

    /// Whether each permission and each refusal of one command also counts for the other one (`_approval_identity`).
    #[must_use]
    pub fn are_equal(&self, command: &str, other: &str) -> bool {
        self.guard.are_equal(command, other)
    }

    async fn ask(&self, question: Question) -> Decision {
        let withdrawal = Withdrawal {
            guard: &self.guard,
            stop: Interrupt::new(),
        };
        let ctx = ApprovalContext {
            interrupt: withdrawal.stop.clone(),
            ..self.guard.parts.ctx.clone()
        };
        let guard = Arc::clone(&self.guard);
        let mut answer = tokio::task::spawn_blocking(move || guard.decide(&question, &ctx));
        let answer = tokio::select! {
            biased;
            answer = &mut answer => answer,
            () = self.guard.parts.ctx.interrupt.stopped() => {
                withdrawal.end();
                answer.await
            }
        };
        answer.unwrap_or_else(|error| {
            error!(target: "approval.gate", "Approval check failed: {error}");
            Decision::Deny(Box::new(Denial::new(
                "BLOCKED: the approval check failed, so this action did not run. Do NOT retry it by another route; \
                 report the failure to the user.",
            )))
        })
    }
}

/// Ends the wait of one question when the turn stops, and also when the caller no longer waits for the answer: an open
/// question that starts nothing would mislead the person.
struct Withdrawal<'a> {
    guard: &'a Guard,
    stop: Interrupt,
}

impl Withdrawal<'_> {
    fn end(&self) {
        let ToolGateParts { ctx, state, .. } = &self.guard.parts;
        self.stop.stop(ctx.interrupt.reason().as_deref());
        state.wake_waits(&ctx.session_key);
    }
}

impl Drop for Withdrawal<'_> {
    fn drop(&mut self) {
        self.end();
    }
}

impl ApprovalGate for ToolGate {
    fn check<'a>(&'a self, request: &'a ApprovalRequest) -> BoxFuture<'a, Decision> {
        match Question::read(&request.kind) {
            Some(question) => Box::pin(self.ask(question)),
            None => DenyAllApprovalGate.check(request),
        }
    }

    fn human_wait(&self) -> Option<&HumanWaitClock> {
        Some(&self.guard.parts.ctx.human_wait)
    }
}

impl Guard {
    fn decide(&self, question: &Question, ctx: &ApprovalContext) -> Decision {
        let parts = &self.parts;
        let config = (parts.config)();
        let params = GuardParams {
            state: &parts.state,
            config: &config,
            ctx,
            env: &parts.env,
            prompter: None,
            smart_reviewer: parts.reviewer.as_deref(),
            blocked_scripts_hermes_home: parts.hermes_home.as_deref(),
        };
        match question {
            Question::Command(command) => {
                let decision = check_all_command_guards(
                    command,
                    &parts.env_type,
                    parts.has_host_access,
                    &params,
                );
                if decision.approved
                    && let Some(description) = &decision.description
                {
                    let reasons = self.reasons.lock();
                    let mut reasons = reasons.unwrap_or_else(PoisonError::into_inner);
                    reasons.insert(command.clone(), description.clone());
                }
                command_answer(decision)
            }
            Question::Instructions {
                targets,
                description,
            } => match ask_instruction_write(targets, description, &params) {
                Ok(()) => Decision::Allow(ApprovalSource::User(ApprovalScope::Once)),
                Err(refusal) => instruction_answer(&refusal, targets),
            },
            Question::Write { class, targets } => write_answer(class.ask(targets, &params)),
        }
    }

    fn are_equal(&self, command: &str, other: &str) -> bool {
        let ToolGateParts {
            state, ctx, env, ..
        } = &self.parts;
        let config = (self.parts.config)();
        let home = ctx.profile_routed_home.as_deref();
        let on_disk = config.command_allowlist.iter().cloned();
        state.sync_permanent_from_disk(home, on_disk);
        let allowed = state.permanent_patterns(home);
        let identity = |command: &str| {
            (
                detect_hardline_command(command, env),
                hardline_scan_incomplete(command, env),
                detect_dangerous_command(command, env),
                check_sudo_stdin_guard(command, env),
                env.runtime_protection.command_deletes_runtime(command),
                match_user_deny_rule(command, deny_rules_for(&config), env),
                command_matches_permanent_allowlist(command, &allowed),
            )
        };
        identity(command) == identity(other)
    }
}

fn allowed(decision: ApprovalDecision) -> Decision {
    Decision::Allow(if let Some(scope) = decision.user_choice {
        ApprovalSource::User(scope)
    } else if decision.smart_approved {
        ApprovalSource::Smart
    } else if decision.pre_approved.is_empty() {
        ApprovalSource::NotNeeded
    } else {
        ApprovalSource::Earlier(decision.pre_approved.into_iter().map(earlier).collect())
    })
}

fn earlier(entry: PreApprovalEntry) -> EarlierApproval {
    EarlierApproval {
        pattern_key: String::new(),
        description: entry.description,
        scope: match entry.scope {
            PreApprovalScope::Session => ApprovalScope::Session,
            PreApprovalScope::Allowlist | PreApprovalScope::Permanent => ApprovalScope::Always,
        },
        rule: entry.rule,
    }
}

fn command_answer(decision: ApprovalDecision) -> Decision {
    if decision.approved {
        return allowed(decision);
    }
    if decision.status.as_deref() == Some("pending_approval") {
        return Decision::Stage {
            message: decision.description.unwrap_or_default(),
        };
    }
    denied(decision)
}

fn denied(decision: ApprovalDecision) -> Decision {
    Decision::Deny(Box::new(Denial {
        message: decision.message.unwrap_or_default(),
        user_summary: decision.user_summary,
        outcome: decision.outcome,
        pattern_key: decision.pattern_key,
        description: decision.description,
        reason: decision.deny_reason,
        hardline: decision.hardline,
        user_rule: decision.user_deny,
        smart: decision.smart_denied,
    }))
}

fn write_answer(mut decision: ApprovalDecision) -> Decision {
    if decision.approved {
        return allowed(decision);
    }
    // The file tools show the message of a refusal only when it has an outcome.
    decision.outcome.get_or_insert_with(|| "blocked".to_owned());
    denied(decision)
}

fn instruction_answer(refusal: &InstructionRefusal, targets: &str) -> Decision {
    let (outcome, reason) = match refusal {
        InstructionRefusal::Nobody => (None, None),
        InstructionRefusal::Denied => (Some("denied"), None),
        InstructionRefusal::TimedOut => (Some("timeout"), None),
        InstructionRefusal::NotDelivered => (Some("notify_failed"), None),
        InstructionRefusal::Withdrawn(cause) => (Some("cancelled"), Some(cause.clone())),
        InstructionRefusal::Unanswered(cause) => (Some("unanswered"), Some(cause.clone())),
    };
    Decision::Deny(Box::new(Denial {
        outcome: outcome.map(str::to_owned),
        reason,
        ..Denial::new(refusal.message(targets))
    }))
}
