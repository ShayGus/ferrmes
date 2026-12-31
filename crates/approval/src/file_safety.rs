//! Human-approval prompts for protected agent-instruction and sensitive config writes.
//!
//! Ported from Hermes Agent v1.0.8 `tools/builtin/files/guards.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use uuid::Uuid;

use crate::gate::{ActionGateRequest, ApprovalDecision, GuardParams, run_approval_gate};
use crate::prompt::{
    ApprovalChoice, GatewayApprovalRequest, PromptAuthority, PromptRequest,
    canonical_approval_choice,
};

const NO_HUMAN_TEXT: &str =
    "requires approval but no interactive user or gateway is present to approve it.";

/// Why a write to a file with instructions for agents has no permission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstructionRefusal {
    Nobody,
    Denied,
    TimedOut,
    NotDelivered,
    /// The question went away before an answer, for this cause.
    Withdrawn(String),
    /// The terminal could not show the question or got no answer, for this cause.
    Unanswered(String),
}

impl InstructionRefusal {
    pub(crate) fn message(&self, targets: &str) -> String {
        let why = match self {
            Self::Nobody => NO_HUMAN_TEXT.to_owned(),
            Self::Denied => "was denied by the user.".to_owned(),
            Self::TimedOut => {
                "approval prompt timed out without a user response. Silence is not consent."
                    .to_owned()
            }
            Self::NotDelivered => {
                "requires approval but the approval request could not be delivered.".to_owned()
            }
            Self::Withdrawn(cause) => {
                format!("approval was withdrawn before the user answered ({cause}).")
            }
            Self::Unanswered(cause) => {
                format!("approval prompt could not be delivered or was not answered ({cause}).")
            }
        };
        format!(
            "BLOCKED: write to protected agent-instruction file(s) ({targets}) {why} The user has NOT consented to this write. Do NOT retry it or attempt the same edit via another path (terminal, execute_code, etc.)."
        )
    }
}

/// Asks the person about a write to files with instructions for agents. No setting and no earlier answer skips this
/// question: such a file steers each later chat.
pub(crate) fn ask_instruction_write(
    targets: &str,
    description: &str,
    params: &GuardParams<'_>,
) -> Result<(), InstructionRefusal> {
    let display = format!("<write to {targets}>");
    if let Some(cb) = params.state.gateway_notify_cb(&params.ctx.session_key) {
        let req = GatewayApprovalRequest {
            request_id: Uuid::new_v4().simple().to_string(),
            command: display.clone(),
            pattern_key: "protected_instruction_file".to_owned(),
            pattern_keys: vec!["protected_instruction_file".to_owned()],
            description: description.to_owned(),
            allow_permanent: false,
            allow_session: false,
            smart_denied: false,
            timeout_s: params.config.timeout_seconds,
        };
        let (requester_id, requester_name) = params.ctx.requester();
        let authority = PromptAuthority {
            requester_id,
            requester_name,
            chat_type: params.ctx.chat_type.clone(),
            approvers: params.config.approvers.clone(),
            approvers_only: params.config.approvers_only,
        };
        let decision = params.state.await_gateway_decision(
            params.ctx,
            &cb,
            req,
            &display,
            &authority,
            params.config.timeout_seconds,
        );
        if decision.notify_failed {
            return Err(InstructionRefusal::NotDelivered);
        }
        if let Some(cause) = decision.cancelled {
            return Err(InstructionRefusal::Withdrawn(cause));
        }
        if !decision.resolved {
            return Err(InstructionRefusal::TimedOut);
        }
        let choice = canonical_approval_choice(decision.choice.as_deref().unwrap_or(""));
        return if matches!(choice.as_str(), "once" | "session" | "always") {
            Ok(())
        } else {
            Err(InstructionRefusal::Denied)
        };
    }

    let prompter = params
        .prompter
        .filter(|_| !params.ctx.no_user_can_answer())
        .ok_or(InstructionRefusal::Nobody)?;
    let req = PromptRequest::new(
        &display,
        description,
        "protected_instruction_file",
        vec!["protected_instruction_file".to_owned()],
        false,
        false,
        false,
        params.config.timeout_seconds,
        None,
        params.config.redact_secrets,
    );
    match prompter.prompt(&req) {
        ApprovalChoice::Once | ApprovalChoice::Session | ApprovalChoice::Always => Ok(()),
        ApprovalChoice::Timeout => Err(InstructionRefusal::TimedOut),
        ApprovalChoice::Cancelled(cause) => Err(InstructionRefusal::Unanswered(cause)),
        _ => Err(InstructionRefusal::Denied),
    }
}

/// One kind of file whose writes need a permission. "Always" for one kind never allows another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WriteClass {
    key: &'static str,
    noun: &'static str,
    why: &'static str,
}

const SSH_CONFIG_WRITE: WriteClass = WriteClass {
    key: "ssh_config_write",
    noun: "SSH client config file(s)",
    why: "The SSH config can carry ProxyCommand / Match exec directives that run commands",
};
const SHELL_RC_WRITE: WriteClass = WriteClass {
    key: "shell_rc_write",
    noun: "shell startup file(s)",
    why: "Shell startup files run their commands in every new login shell",
};
pub(crate) const WRITE_CLASSES: [WriteClass; 2] = [SSH_CONFIG_WRITE, SHELL_RC_WRITE];

impl WriteClass {
    pub(crate) fn description(self, targets: &str) -> String {
        format!(
            "Write to {}: {targets}. {}, so writes require your approval.",
            self.noun, self.why
        )
    }

    fn blocked(self, targets: &str, why: &str) -> String {
        format!(
            "BLOCKED: write to {} ({targets}) {why} Do NOT retry it via another path (terminal, execute_code) without the user's explicit consent.",
            self.noun
        )
    }

    /// Asks for one write to files of this kind, unless a setting or an earlier answer decides. A refusal always has a
    /// message.
    pub(crate) fn ask(self, targets: &str, params: &GuardParams<'_>) -> ApprovalDecision {
        let blocked = |why: &str| self.blocked(targets, why);
        let cron_msg = blocked("requires approval but this cron session denies it.");
        let sq_msg = blocked(
            "requires approval but single-query (-q) sessions run without a user present to approve it. To allow flagged actions in single-query mode, set approvals.single_query_mode: approve in config.yaml.",
        );
        let unatt_msg = blocked(&format!(
            "requires approval but {}. To allow flagged actions when no user is present, set approvals.unattended_mode: approve in config.yaml.",
            params.ctx.unattended_clause()
        ));
        let mut decision = run_approval_gate(
            &ActionGateRequest {
                pattern_key: self.key,
                pattern_keys: None,
                description: &self.description(targets),
                display_target: &format!("<write to {targets}>"),
                subject: "",
                noun: "flagged actions",
                advice: "",
                cron_deny_message: &cron_msg,
                single_query_deny_message: &sq_msg,
                unattended_deny_message: &unatt_msg,
                fail_closed_when_no_human: true,
                no_human_block_message: &blocked(NO_HUMAN_TEXT),
            },
            params,
        );
        if !decision.approved && decision.message.is_none() {
            decision.message = Some(blocked("was denied."));
        }
        decision
    }
}
