//! The slash commands `/approve`, `/deny`, `/yolo` and `/approvals` of a chat on this computer: what they do and the text
//! that the person reads.
//!
//! Ported from Hermes Agent v1.0.8 `gateway/slash_commands.py` and `hermes_cli/approval_mode.py`, with the English texts
//! of `locales/en.yaml` (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_redact::python::is_space;
use tracing::info;

use crate::{
    approval_actor::{Answerer, is_admin, refusal},
    config::ApprovalMode,
    gate::ApprovalState,
    yolo::toggle_session_yolo,
};

/// The most of a reason after `/deny` that the model gets, in characters.
const LONGEST_REASON: usize = 280;

/// `/approve [all] [session|always]`: the waiting commands run. Without `all` it is the oldest one.
pub fn approve(
    state: &ApprovalState,
    session_key: &str,
    sender: &Answerer<'_>,
    args: &str,
) -> String {
    const NOTHING: &str = "No pending command to approve.";
    let args = args.to_lowercase();
    let words: Vec<&str> = words(&args).collect();
    let has = |names: &[&str]| words.iter().any(|word| names.contains(word));
    let (choice, scope) = if has(&["always", "permanent", "permanently"]) {
        ("always", " (pattern approved permanently)")
    } else if has(&["session", "ses"]) {
        ("session", " (pattern approved for this session)")
    } else {
        ("once", "")
    };
    let requests = match chosen(state, session_key, sender, has(&["all"]), choice) {
        Ok(requests) if requests.is_empty() => return NOTHING.to_owned(),
        Ok(requests) => requests,
        Err(refusal) => return refusal,
    };
    // Exactly the questions whose rules this sender passed, and never "the oldest one" again: it can be another one now.
    let ids: Vec<&str> = requests.iter().map(String::as_str).collect();
    let Some(count) = state.approve_gateway_text_requests(session_key, choice, &ids) else {
        let notice = "The full approval prompt is too long for this platform, so only Deny is offered. Review it in the \
                      CLI or Desktop app.";
        return if ids.len() > 1 {
            format!("⛔ (0/{}) — {notice}", ids.len())
        } else {
            notice.to_owned()
        };
    };
    if count == 0 {
        return NOTHING.to_owned();
    }
    info!(target: "gateway.run", "User approved {count} dangerous command(s) via /approve ({choice})");
    if count == 1 {
        format!("✅ Command approved{scope}. The agent is resuming...")
    } else {
        format!("✅ Commands approved{scope} ({count} commands). The agent is resuming...")
    }
}

/// `/deny [all] [reason]`: the waiting commands do not run, and the model gets the reason.
pub fn deny(state: &ApprovalState, session_key: &str, sender: &Answerer<'_>, args: &str) -> String {
    const NOTHING: &str = "No pending command to deny.";
    let args = args.trim_matches(is_space);
    let first = words(args).next().unwrap_or_default();
    let is_for_all = first.to_lowercase() == "all";
    let reason = if is_for_all {
        args[first.len()..].trim_matches(is_space)
    } else {
        args
    };
    let reason: String = reason.chars().take(LONGEST_REASON).collect();
    let reason = reason.trim_matches(is_space);
    let requests = match chosen(state, session_key, sender, is_for_all, "deny") {
        Ok(requests) => requests,
        Err(refusal) => return refusal,
    };
    let answers = requests.iter().map(|id| {
        state.resolve_gateway_approval(session_key, "deny", false, Some(reason), Some(id))
    });
    let count: usize = answers.sum();
    if count == 0 {
        return NOTHING.to_owned();
    }
    let (log, relayed) = if reason.is_empty() {
        ("", String::new())
    } else {
        let relayed = format!(" Reason relayed to the agent: \"{reason}\"");
        (" (with reason)", relayed)
    };
    info!(target: "gateway.run", "User denied {count} dangerous command(s) via /deny{log}");
    if count == 1 {
        format!("❌ Command denied.{relayed}")
    } else {
        format!("❌ Commands denied ({count} commands).{relayed}")
    }
}

/// The questions that the command answers: all of them or the oldest one. A question that this sender may not answer
/// refuses the whole command.
fn chosen(
    state: &ApprovalState,
    session_key: &str,
    sender: &Answerer<'_>,
    is_for_all: bool,
    choice: &str,
) -> Result<Vec<String>, String> {
    let mut requests = state.list_gateway_approval_authority(session_key);
    if !is_for_all {
        requests.truncate(1);
    }
    let checked = requests.into_iter().map(|(id, authority)| {
        refusal(&authority, sender, choice).map_or(Ok(id), |refusal| Err(refusal.text()))
    });
    checked.collect()
}

/// `/yolo`: turns the questions of this chat off, or on again.
///
/// `persisted` is the key `yolo` on the routing entry of the chat. `save` writes the new value to it, so that the choice
/// survives a restart (`SessionStore.set_session_yolo`): it runs before the change counts, and an error only gives a
/// warning in the log.
pub fn yolo(
    state: &ApprovalState,
    session_key: &str,
    sender: &Answerer<'_>,
    persisted: bool,
    save: impl FnOnce(bool) -> Result<(), String>,
) -> String {
    let enable = !(persisted || state.is_session_yolo_enabled(session_key));
    // The way back to the questions is open to everyone.
    if enable && !is_admin(sender) {
        return "Only gateway admins can turn on YOLO mode.".to_owned();
    }
    toggle_session_yolo(state, session_key, Some(enable), persisted, Some(save));
    if enable {
        "⚡ YOLO mode **ON** for this session — all commands auto-approved. Use with caution."
            .to_owned()
    } else {
        "⚠️ YOLO mode **OFF** for this session — dangerous commands will require approval."
            .to_owned()
    }
}

/// Why `config.yaml` did not take a new mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModeNotSaved {
    /// The managed settings pin the key. The text is that of `ConfigLockedError`, and can be empty.
    Managed(String),
    Failed(String),
}

/// `/approvals [manual|smart|off]`: shows or changes `approvals.mode` in the `config.yaml` of the profile.
///
/// `read` gives the mode that counts now. `save` writes the new one as `hermes config set approvals.mode` does: a quoted
/// text, because a bare `off` is a boolean in YAML 1.1.
pub fn approvals(
    sender: &Answerer<'_>,
    args: &str,
    read: impl Fn() -> ApprovalMode,
    save: impl FnOnce(ApprovalMode) -> Result<(), ModeNotSaved>,
) -> String {
    let word = args.trim_matches(is_space).to_lowercase();
    let settled = |mode: ApprovalMode| {
        format!(
            "Approval mode: {} (persistent profile setting).",
            mode.as_str()
        )
    };
    if word.is_empty() {
        return settled(read());
    }
    if !is_admin(sender) {
        return "Only gateway admins can change the persistent approval mode.".to_owned();
    }
    let modes = [ApprovalMode::Manual, ApprovalMode::Smart, ApprovalMode::Off];
    let Some(mode) = modes.into_iter().find(|mode| mode.as_str() == word) else {
        return "Usage: /approvals [manual|smart|off]".to_owned();
    };
    match save(mode) {
        Ok(()) => {}
        Err(ModeNotSaved::Managed(why)) => {
            let why = why.trim_matches(is_space);
            return if why.is_empty() {
                "Approval mode is managed and cannot be changed.".to_owned()
            } else {
                why.to_owned()
            };
        }
        Err(ModeNotSaved::Failed(why)) => return format!("Failed to save approval mode: {why}"),
    }
    let effective = read();
    if effective == mode {
        settled(effective)
    } else {
        format!(
            "Approval mode remains {}; the requested value did not become effective.",
            effective.as_str()
        )
    }
}

/// `text.split()`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}
