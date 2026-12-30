//! What the person reads when a turn ends without a usual answer (`agent/turn_explainers.py`, `agent/turn_finalizer.py`,
//! `agent/turn_failure_copy.py`, `agent/turn_tool_tally.py`, and the English texts of `locales/en.yaml`).

use ferrmes_storage::RECOVERY_GUIDE;
use ferrmes_types::Effect;
use serde_json::Value;

use super::signs::SENTENCE_ENDS;
use crate::{
    executor::ExecutedToolResult,
    json_fmt::{json_loads, strip},
    traits::ToolOutput,
};

const NOT_PROCESSED: &str =
    "Your request was not processed. Send it again if you still want me to carry it out.";
const NOT_COMPLETE: &str = "This turn did not complete. Some actions may already have run; verify their effects before \
    resending.";
const CHECK_ACTIONS: &str =
    "Some tools may have run. Check what happened before repeating any action.";

/// What the text about the end of a turn names.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExitFacts<'a> {
    pub model: &'a str,
    /// Why `state.db` did not take a message ([`cause_in`](ferrmes_storage::cause_in)). Empty: nobody knows.
    pub storage_cause: &'a str,
    /// The answer of [`tools_may_have_run`] for any round of the turn.
    pub tools_may_have_run: bool,
    /// The home folder as the person writes it, such as `~/.hermes`.
    pub home: &'a str,
    /// [`profile_option`](ferrmes_storage::profile_option)
    pub profile_option: &'a str,
    pub database: &'a str,
    pub backups: &'a str,
}

/// The text about an end that is no answer of the model. `None`: the reason needs none.
///
/// Hermes: `_format_turn_completion_explanation`.
#[must_use]
pub fn exit_explanation(exit_reason: &str, facts: &ExitFacts<'_>) -> Option<String> {
    let text = match exit_reason {
        "session_persistence_failed" => storage_text(facts),
        reason => usual_text(reason)?.replace("{model}", non_empty(facts.model, "The model")),
    };
    Some(format!("⚠️ No reply: {text}"))
}

fn non_empty<'a>(text: &'a str, other: &'a str) -> &'a str {
    if text.is_empty() { other } else { text }
}

fn usual_text(exit_reason: &str) -> Option<&'static str> {
    Some(match exit_reason {
        "empty_response_exhausted" => {
            "{model} didn't produce a reply this time, even after retries. Send `continue` to try again, or switch \
             models with /model."
        }
        "all_retries_exhausted_no_response" => {
            "the model provider didn't answer after all retries. Send /retry, or switch models with /model."
        }
        "partial_stream_recovery" => {
            "streaming stopped early and only a partial response was recovered. Send `continue` to resume from where it \
             stopped."
        }
        "fallback_prior_turn_content" => {
            "no new content was produced this turn; showing recovered prior context. Send `continue` to retry."
        }
        "redirect_restart_limit_exceeded" => {
            "the request was cancelled by a new correction on every attempt, so the turn stopped instead of retrying \
             forever. Your last correction is queued as the next message."
        }
        "rebuilt_restart_limit_exceeded" => {
            "every provider in the fallback chain kept failing over, so the turn stopped instead of retrying forever. \
             Send `continue` or switch provider."
        }
        "budget_exhausted" => {
            "the per-turn iteration/cost budget was exhausted before a final answer. Send `continue` to keep going."
        }
        "ollama_runtime_context_too_small" => {
            "the local model's context window was too small to finish. Increase the context size or use a larger model."
        }
        "pending_tool_result" => {
            "the turn stopped while a tool result was still pending and the model produced no follow-up text. Send \
             `continue` to let it summarize."
        }
        reason if reason.starts_with("interrupted_during_api_call") => {
            "the request was interrupted mid-call before a reply was received. Send `continue` to retry."
        }
        reason if reason.starts_with("max_iterations_reached") => {
            "the maximum tool-iteration limit was reached before a final answer. Send `continue` to keep going, or \
             raise `max_iterations`."
        }
        reason if reason.starts_with("error_near_max_iterations") => {
            "an error occurred near the iteration limit before a final answer. Check the tool output above, then send \
             `continue`."
        }
        reason if reason.starts_with("repeated_outer_errors") => {
            "the turn kept failing with repeated errors and was stopped early instead of retrying forever. Check the \
             errors above, then send `continue` to retry."
        }
        _ => return None,
    })
}

fn storage_text(facts: &ExitFacts<'_>) -> String {
    let text = match (facts.storage_cause, facts.tools_may_have_run) {
        // The advice to send the message again could repeat what a tool did.
        ("locked", true) => {
            return format!("session storage was busy. {CHECK_ACTIONS}");
        }
        ("compression" | "turn_lease", true) => {
            return format!("Hermes couldn't save this tool round. {CHECK_ACTIONS}");
        }
        (cause, _) => cause_text(cause),
    };
    let text = text
        .replace("{home}", facts.home)
        .replace("{profile_arg}", facts.profile_option)
        .replace("{db_path}", facts.database)
        .replace("{backups_dir}", facts.backups)
        .replace("{recovery_docs}", RECOVERY_GUIDE);
    if facts.tools_may_have_run {
        format!("{text} {CHECK_ACTIONS}")
    } else {
        text
    }
}

fn cause_text(cause: &str) -> &'static str {
    match cause {
        "compression" => {
            "the turn was stopped because another process was compressing this session. Your message should already be \
             saved — please send it again after compression completes."
        }
        "compression_closed" => {
            "the turn was stopped because this session was rotated by context compression and its live continuation \
             could not be adopted. The storage itself is healthy — refresh the client (or start a new turn) so it picks \
             up the new session id, then send your message again."
        }
        "turn_lease" => {
            "the turn was stopped because another Hermes process took over this session. Your reply was not saved — wait \
             for the other process to finish, then send your message again."
        }
        "session_row_missing" => {
            "this session was deleted from storage while the chat was still open, and Hermes could not recreate it, so \
             this message was not saved. Send your message again; if it keeps failing, run `hermes \
             {profile_arg}doctor`."
        }
        "locked" => {
            "the turn was stopped because session storage was busy (another Hermes process was writing to the state \
             database). Your message should already be saved — please send it again in a moment."
        }
        "replaced" => {
            "the session database file was replaced while Hermes was running, so this message was not saved (a copy is \
             kept in {home}/sessions/). Stop Hermes (`hermes {profile_arg}gateway stop`), run `hermes \
             {profile_arg}doctor` — not `hermes {profile_arg}doctor --fix`, which would repair the wrong file in place \
             — then start it again and send your message once more. Advanced recovery steps are in the log."
        }
        "deleted_wal" => {
            "another Hermes process still holds an old copy of the session database's write-ahead log, so Hermes \
             stopped writing to keep the file safe and this message was not saved (a copy is kept in {home}/sessions/). \
             Nothing is lost. Quit every Hermes process on this profile (Desktop app, `hermes {profile_arg}gateway \
             stop`, dashboard, cron), run `hermes {profile_arg}doctor` — it names any process still holding the log — \
             then start Hermes again and send your message once more. Do not run `doctor --fix` or delete any state.db \
             files while they run. Guide: {recovery_docs}"
        }
        "corrupt" => {
            "the turn was stopped because the state database reported structural corruption (the transcript would have \
             been lost on restart). Freeing disk space will not help. Recovery options:\n\
             1. Run `hermes {profile_arg}doctor --fix`\n\
             2. Stop the gateway, then recover with:\n   \
             hermes {profile_arg}sessions recover --source {db_path} --inspect-only\n   \
             (if it reports recoverable) hermes {profile_arg}sessions recover --source {db_path} --output \
             recovered-state.db\n   \
             — recovery snapshots the damaged file first; do NOT run `sqlite3 ... \".recover\"` against the live \
             state.db, a vulnerable sqlite3 CLI can corrupt it further\n\
             3. Restore from a backup in {backups_dir}/\n\
             Then send your message again."
        }
        "fts_index" => {
            "the turn was stopped because the session search index (FTS5) is corrupt and could not be detached, so this \
             message was not saved. The message store itself is not damaged: do not run recovery tools or restore a \
             backup. Run `hermes {profile_arg}doctor --fix` (or restart Hermes, which repairs the index on open), then \
             send your message again."
        }
        "disk" => {
            "Hermes couldn't save this conversation to disk, so it stopped rather than lose your messages. The disk is \
             probably full: free some space (or fix the permissions on {home}/state.db), then send your message again."
        }
        _ => {
            "Hermes couldn't save this conversation, so it stopped rather than lose your messages. Possible causes: the \
             drive is out of room, or another Hermes process is holding the database. Close other Hermes windows, run \
             `hermes {profile_arg}doctor` to check storage, then send your message again."
        }
    }
}

/// The answer with the text about the end of the turn, if the answer is empty or broken. `None`: it stays as it is.
///
/// Hermes does this only if `display.turn_completion_explainer` is on and the person did not stop the turn
/// (`_explain_abnormal_exit`). The chat keeps the answer without this text.
#[must_use]
pub fn explained_answer(answer: &str, exit_reason: &str, facts: &ExitFacts<'_>) -> Option<String> {
    let text = strip(answer);
    let is_empty = text.is_empty() || text == "(empty)";
    let is_cut = !exit_reason.starts_with("text_response")
        && exit_reason != "fallback_prior_turn_content"
        && text.chars().count() <= 24
        && !text.ends_with(SENTENCE_ENDS)
        && !text.ends_with(['`', ')']);
    if !is_empty && !is_cut && exit_reason != "partial_stream_recovery" {
        return None;
    }
    let explanation = exit_explanation(exit_reason, facts)?;
    Some(if is_empty {
        explanation
    } else {
        format!("{text}\n\n{explanation}")
    })
}

/// The answer that closes a failed turn in the chat. `rows` are the messages of the turn.
#[must_use]
pub fn failed_turn_notice(rows: &[Value]) -> &'static str {
    let has_acted = rows.iter().any(|row| {
        let has_calls = || {
            row["tool_calls"]
                .as_array()
                .is_some_and(|calls| !calls.is_empty())
        };
        row["role"] == "tool" || row["role"] == "assistant" && has_calls()
    });
    if has_acted {
        NOT_COMPLETE
    } else {
        NOT_PROCESSED
    }
}

/// How a turn failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitFailure {
    /// `failure_reason` for the screens.
    pub code: &'static str,
    pub is_retryable: bool,
    /// False: a screen shows the code, but the turn does not count as failed.
    pub fails_turn: bool,
}

/// The failure that an exit reason stands for, if it is one.
#[must_use]
pub fn exit_reason_failure(exit_reason: &str) -> Option<ExitFailure> {
    const FAILURES: [(&str, &str, bool, bool); 12] = [
        ("empty_response_exhausted", "empty_response", true, false),
        (
            "all_retries_exhausted_no_response",
            "server_error",
            true,
            true,
        ),
        ("pending_tool_result", "loop_error", true, true),
        ("interpreter_shutdown", "interpreter_shutdown", false, true),
        ("local_processing_error", "loop_error", false, false),
        ("repeated_outer_errors", "loop_error", true, true),
        ("error_near_max_iterations", "loop_error", true, true),
        (
            "context_compression_timeout",
            "context_overflow",
            false,
            true,
        ),
        (
            "context_compression_exhausted",
            "context_overflow",
            false,
            true,
        ),
        (
            "ollama_runtime_context_too_small",
            "context_overflow",
            false,
            true,
        ),
        ("redirect_restart_limit_exceeded", "loop_error", true, false),
        ("rebuilt_restart_limit_exceeded", "loop_error", true, false),
    ];
    let failure = FAILURES
        .into_iter()
        .find(|(prefix, ..)| exit_reason.starts_with(prefix));
    failure.map(|(_, code, is_retryable, fails_turn)| ExitFailure {
        code,
        is_retryable,
        fails_turn,
    })
}

/// Whether a call of a round may have changed something, although `state.db` does not have the round. A call that a
/// guardrail or the approval refused did not run, and neither did one that never started.
#[must_use]
pub fn tools_may_have_run(results: &[ExecutedToolResult]) -> bool {
    results.iter().any(|result| {
        let text = match &result.display_output {
            ToolOutput::Text(text) => text.as_str(),
            ToolOutput::Multimodal { .. } => "",
        };
        if result.blocked {
            // Hermes has no proof for these calls, so it counts them.
            return text.starts_with(r#"{"error": "Invalid tool arguments""#);
        }
        let is_refused = result.tool_name == "terminal" && is_refused_command(text);
        result.effect != Some(Effect::Nothing) && !is_refused
    })
}

/// `_guard_refused`
fn is_refused_command(output: &str) -> bool {
    if output.chars().count() >= 65536 || !strip(output).starts_with('{') {
        return false;
    }
    let Ok(output) = json_loads(output) else {
        return false;
    };
    let has_code = matches!(output["exit_code"].as_i64(), Some(-1 | 1));
    let is_refused = matches!(
        output["status"].as_str(),
        Some("blocked" | "pending_approval")
    ) || output["approval_pending"] == true;
    output["output"] == "" && has_code && output.get("error").is_some() && is_refused
}
