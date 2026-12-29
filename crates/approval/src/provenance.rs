//! Provenance notes explaining why a flagged command ran without a prompt.
//!
//! Ported from Hermes Agent v1.0.8 `approval/provenance.py` (MIT, see `test-kit/HERMES-LICENSE`).

use serde::{Deserialize, Serialize};

/// Scope that pre-approved a flagged command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreApprovalScope {
    Allowlist,
    Permanent,
    Session,
}

impl PreApprovalScope {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowlist => "allowlist",
            Self::Permanent => "permanent",
            Self::Session => "session",
        }
    }
}

/// One pre-approval provenance entry on an approved guard decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreApprovalEntry {
    pub description: String,
    pub scope: PreApprovalScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// One-sentence `approval` note for a guard result's `pre_approved` entries.
#[must_use]
pub fn preapproval_note(entries: &[PreApprovalEntry]) -> String {
    let flagged = entries
        .iter()
        .map(|e| e.description.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let mut reasons: Vec<String> = Vec::new();
    for entry in entries {
        let base_phrase = match entry.scope {
            PreApprovalScope::Allowlist => {
                let rule = entry.rule.as_deref().unwrap_or("");
                format!("the command_allowlist entry `{rule}` in config.yaml")
            }
            PreApprovalScope::Permanent => "an 'always' approval the user saved earlier".to_owned(),
            PreApprovalScope::Session => {
                "an approval the user gave earlier in this session".to_owned()
            }
        };
        let phrase = if entries.len() > 1 {
            format!("{}: {base_phrase}", entry.description)
        } else {
            base_phrase
        };
        if !reasons.contains(&phrase) {
            reasons.push(phrase);
        }
    }
    format!(
        "Command was flagged ({flagged}) and auto-approved by {}.",
        reasons.join("; ")
    )
}
