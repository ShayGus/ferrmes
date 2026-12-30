//! Approval prompt model, canonical choices, display redaction, and CLI formatting.
//!
//! Ported from Hermes Agent v1.0.8 `approval/prompt.py` and `approval/gate.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_redact::{Redactor, Shown, python::is_space};
use ferrmes_types::python_text::to_python;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The only canonical answers that grant consent (allow-list, never deny-list).
pub const CONSENT_ANSWERS: &[&str] = &["once", "session", "always"];

/// User or system response to an approval prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApprovalChoice {
    Once,
    Session,
    Always,
    Deny,
    Timeout,
    /// Prompt never reached a human or was withdrawn; carries the cause.
    Cancelled(String),
    /// Unrecognized answer (refused fail-closed).
    Unrecognized(String),
}

impl ApprovalChoice {
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Once => "once",
            Self::Session => "session",
            Self::Always => "always",
            Self::Deny => "deny",
            Self::Timeout => "timeout",
            Self::Cancelled(_) => "cancelled",
            Self::Unrecognized(raw) => raw.as_str(),
        }
    }

    #[must_use]
    pub const fn is_consent(&self) -> bool {
        matches!(self, Self::Once | Self::Session | Self::Always)
    }
}

/// Normalize a platform adapter's approval answer onto Hermes's canonical vocabulary.
///
/// Affirmative aliases (`approve`, `approved`, `allow`) map to `"once"`, the narrowest scope.
/// Anything else is returned normalized (trimmed & lowercased) so non-consent values fail closed.
#[must_use]
pub fn canonical_approval_choice(choice: &str) -> String {
    let normalized = choice.trim_matches(is_space).to_lowercase();
    match normalized.as_str() {
        "approve" | "approved" | "allow" => "once".to_owned(),
        _ => normalized,
    }
}

/// Parse a canonicalized choice string into an [`ApprovalChoice`].
#[must_use]
pub fn parse_canonical_choice(raw: &str) -> ApprovalChoice {
    let canonical = canonical_approval_choice(raw);
    match canonical.as_str() {
        "once" => ApprovalChoice::Once,
        "session" => ApprovalChoice::Session,
        "always" => ApprovalChoice::Always,
        "deny" => ApprovalChoice::Deny,
        "timeout" => ApprovalChoice::Timeout,
        "cancelled" => ApprovalChoice::Cancelled("no answer".to_owned()),
        _ => ApprovalChoice::Unrecognized(canonical),
    }
}

/// Parse interactive CLI stdin input according to Hermes `prompt.py`.
#[must_use]
pub fn parse_cli_choice(input: &str, allow_permanent: bool, once_only: bool) -> ApprovalChoice {
    let trimmed = input.trim_matches(is_space).to_lowercase();
    if once_only {
        return match trimmed.as_str() {
            "o" | "once" => ApprovalChoice::Once,
            _ => ApprovalChoice::Deny,
        };
    }
    match trimmed.as_str() {
        "o" | "once" => ApprovalChoice::Once,
        "s" | "session" => ApprovalChoice::Session,
        "a" | "always" => {
            if allow_permanent {
                ApprovalChoice::Always
            } else {
                ApprovalChoice::Session
            }
        }
        _ => ApprovalChoice::Deny,
    }
}

/// Redact a command or description for user-visible approval prompts (`redact_approval_display`). `text` is one of
/// [`ferrmes_types::python_text`], and half of a surrogate pair is visible in the answer.
#[must_use]
pub fn redact_approval_display(text: &str, redact_secrets: bool) -> String {
    Redactor::new(redact_secrets).redact_shown(&*to_python(text), Shown::Command, false)
}

/// Redacted request payload presented to a CLI/TUI prompter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptRequest {
    pub display_command: String,
    pub display_description: String,
    pub pattern_key: String,
    pub pattern_keys: Vec<String>,
    pub allow_permanent: bool,
    pub allow_session: bool,
    pub smart_denied: bool,
    pub timeout_seconds: u64,
    pub title: Option<String>,
}

impl PromptRequest {
    /// Build a display-redacted [`PromptRequest`].
    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "mirrors Hermes prompt_dangerous_approval signature"
    )]
    pub fn new(
        command: &str,
        description: &str,
        pattern_key: impl Into<String>,
        pattern_keys: Vec<String>,
        allow_permanent: bool,
        allow_session: bool,
        smart_denied: bool,
        timeout_seconds: u64,
        title: Option<String>,
        redact_secrets: bool,
    ) -> Self {
        Self {
            display_command: redact_approval_display(command, redact_secrets),
            display_description: redact_approval_display(description, redact_secrets),
            pattern_key: pattern_key.into(),
            pattern_keys,
            allow_permanent,
            allow_session,
            smart_denied,
            timeout_seconds,
            title,
        }
    }
}

/// Interactive CLI/TUI prompt callback interface.
pub trait ApprovalPrompter: Send + Sync {
    fn prompt(&self, request: &PromptRequest) -> ApprovalChoice;
}

impl<F> ApprovalPrompter for F
where
    F: Fn(&PromptRequest) -> ApprovalChoice + Send + Sync,
{
    fn prompt(&self, request: &PromptRequest) -> ApprovalChoice {
        self(request)
    }
}

/// Render the plain-text CLI prompt matching Hermes `locales/en.yaml`.
#[must_use]
pub fn format_cli_prompt(request: &PromptRequest) -> (String, &'static str) {
    let once_only = request.smart_denied || !request.allow_session;
    let (menu, input_prompt) = if once_only {
        ("      [o]nce  |  [d]eny", "      Choice [o/D]: ")
    } else if request.allow_permanent {
        (
            "      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny",
            "      Choice [o/s/a/D]: ",
        )
    } else {
        (
            "      [o]nce  |  [s]ession  |  [d]eny",
            "      Choice [o/s/D]: ",
        )
    };
    let header = request
        .title
        .clone()
        .unwrap_or_else(|| format!("⚠️  DANGEROUS COMMAND: {}", request.display_description));
    let body = format!(
        "\n  {header}\n      {}\n\n{menu}\n",
        request.display_command
    );
    (body, input_prompt)
}

/// Confirmation line printed after a CLI approval answer (matches `locales/en.yaml`).
#[must_use]
pub const fn cli_choice_confirmation(choice: &ApprovalChoice) -> &'static str {
    match choice {
        ApprovalChoice::Once => "      ✓ Allowed once",
        ApprovalChoice::Session => "      ✓ Allowed for this session",
        ApprovalChoice::Always => "      ✓ Added to permanent allowlist",
        ApprovalChoice::Cancelled(_) => "      ✗ Cancelled",
        _ => "      ✗ Denied",
    }
}

/// Authority snapshot recording who may answer a pending gateway prompt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptAuthority {
    pub requester_id: String,
    pub requester_name: String,
    pub chat_type: String,
    pub approvers: Vec<String>,
    pub approvers_only: bool,
}

impl Default for PromptAuthority {
    fn default() -> Self {
        Self {
            requester_id: String::new(),
            requester_name: String::new(),
            chat_type: String::new(),
            approvers: vec!["*".to_owned()],
            approvers_only: false,
        }
    }
}

/// Whether a coalesced follower shares the same answerers as its leader.
#[must_use]
pub fn same_answerers(leader: &PromptAuthority, follower: &PromptAuthority) -> bool {
    if leader.approvers_only != follower.approvers_only {
        return false;
    }
    let leader_any = leader.approvers.iter().any(|a| a == "*");
    let follower_any = follower.approvers.iter().any(|a| a == "*");
    if leader_any && follower_any {
        return true;
    }
    leader.requester_id == follower.requester_id && leader.approvers == follower.approvers
}

/// Snapshot of a pending gateway approval request sent to gateway notifiers and clients.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayApprovalRequest {
    pub request_id: String,
    pub command: String,
    pub pattern_key: String,
    pub pattern_keys: Vec<String>,
    pub description: String,
    pub allow_permanent: bool,
    pub allow_session: bool,
    pub smart_denied: bool,
    pub timeout_s: u64,
}

/// Outcome returned by a blocking gateway approval wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatewayDecision {
    pub resolved: bool,
    pub choice: Option<String>,
    pub reason: Option<String>,
    pub cancelled: Option<String>,
    pub notify_failed: bool,
    pub coalesced: bool,
}

/// SHA-256 identity digest used to coalesce identical concurrent gateway approvals.
#[must_use]
pub fn identity_digest(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    base16ct::lower::encode_string(&hasher.finalize())
}
