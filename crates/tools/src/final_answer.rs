//! The end of a turn that has tools: what an answer without tool calls means, and what the person reads when the turn
//! ends in another way (`agent/turn_final_response.py`, `agent/turn_empty_response.py` and `stage_tool_call_message` of
//! `agent/turn_tool_round.py`).
//!
//! The rules read and write no chat. A turn asks [`FinalAnswerRules`] about each complete answer without tool calls, and
//! does what [`Next`] says. The rules that a turn without tools has too are not here: a text that the connection cut,
//! the reminder for thoughts without an answer, and the retries of an empty answer.
//!
//! Many texts are from Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use serde_json::Value;
use tracing::{info, warn};

use crate::{executor::is_bare_marker, json_fmt::strip};

mod announcement;
mod exit;
mod limit;
mod reasoning;
mod signs;

pub use exit::{
    ExitFacts, ExitFailure, exit_explanation, exit_reason_failure, explained_answer,
    failed_turn_notice, tools_may_have_run,
};
pub use limit::{
    NO_TURN_LIMIT, SUMMARY_REQUEST, limit_exit_reason, limit_notices, limit_summary,
    resolve_turn_limit, without_limit_summary,
};
pub use reasoning::{ThoughtsOnly, is_local_endpoint};

const LOG: &str = "agent.conversation_loop";

/// These tools clean up after an answer, so the text beside them can be that answer.
const HOUSEKEEPING_TOOLS: [&str; 4] = ["memory", "todo_list", "skill_manage", "session_search"];
/// The `display_kind` of messages that no person wrote.
const MACHINE_MESSAGES: [&str; 3] = [
    "internal_notification",
    "process_complete",
    "async_delegation_complete",
];

const MOST_NUDGES: usize = 2;
const MOST_DROPPED_CALLS: usize = 3;

const HANDOFF_HINT: &str = "[System: Your previous reply repeated the context-compaction handoff instead of answering. \
    That summary is reference only. Reply to the latest user message now.]";
const EMPTY_AFTER_TOOLS_HINT: &str = "You just executed tool calls but returned an empty response. Please process the \
    tool results above and continue with the task.";
const WORK_NUDGE: &str = "[System: Continue now. Execute the required tool calls and only send your final answer after \
    completing the task.]";
const FRAGMENT_NUDGE: &str = "[System: Your previous message ended the turn with a fragment that is not a usable \
    answer. If the task is unfinished, continue it and then give the complete answer. If that fragment WAS your complete \
    answer, send it again exactly as before.]";
const DROPPED_CALL_NUDGE: &str = "Your previous turn indicated a tool call but none was included. Do not narrate a plan \
    or restate intent — issue the actual tool call now to continue the task.";

/// The switches of the rules, and the names for the log.
#[derive(Clone, Debug)]
pub struct FinalAnswerSettings {
    /// A text that only announces the next work is no answer.
    stall_guards: bool,
    /// The same for more kinds of texts, and for fragments. The person must turn it on.
    continues_announcements: bool,
    has_tools: bool,
    model: String,
    provider: String,
}

impl FinalAnswerSettings {
    /// Reads `stall_guards` and `intent_ack_continuation` from the section `agent` of `config.yaml`. `has_tools` says
    /// whether the requests of the turn offer tools.
    #[must_use]
    pub fn new(agent: Option<&Yaml>, has_tools: bool, model: &str, provider: &str) -> Self {
        let setting = |name| agent.and_then(|agent| agent.get(name));
        Self {
            stall_guards: setting("stall_guards").is_none_or(is_true),
            continues_announcements: setting("intent_ack_continuation")
                .is_some_and(|mode| is_on_for(mode, model)),
            has_tools,
            model: model.to_owned(),
            provider: provider.to_owned(),
        }
    }
}

/// `bool(value)`
fn is_true(value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        Yaml::Text(text) => !text.is_empty(),
        Yaml::List(items) => !items.is_empty(),
        Yaml::Map(items) => !items.is_empty(),
        value => value.to_float() != Some(0.0),
    }
}

/// `intent_ack_continuation_mode` for the chat completions API, where `auto` means no.
fn is_on_for(mode: &Yaml, model: &str) -> bool {
    match mode {
        Yaml::Bool(is_on) => *is_on,
        Yaml::Text(text) => ["true", "always", "yes", "on"].contains(&text.to_lowercase().as_str()),
        Yaml::List(parts) => {
            let model = model.to_lowercase();
            parts.iter().any(|part| match part {
                Yaml::Text(part) => model.contains(&part.to_lowercase()),
                _ => false,
            })
        }
        _ => false,
    }
}

/// A complete answer without tool calls.
#[derive(Clone, Copy, Debug)]
pub struct TurnAnswer<'a> {
    /// The text without the blocks of thinking in it, or [`ThoughtsOnly::promoted`].
    pub text: &'a str,
    pub is_promoted: bool,
    /// The model wrote `<think>`, `<thinking>` or `<reasoning>` into its text.
    pub has_inline_thoughts: bool,
    pub finish_reason: &'a str,
    /// The turn has earlier parts of this answer, which the provider cut at its longest length. Or the person stopped
    /// the turn.
    pub is_part: bool,
}

/// What the turn does after an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// The text is the answer of the turn. After the turn joined it with its earlier parts and refused endless
    /// repeats, it asks [`FinalAnswerRules::dropped_call`].
    Answer,
    /// There is no text, and the rules of a turn without tools decide: the reminder, the retries and the end. A repeat
    /// of the summary counts as no text and no thoughts, also if the answer has some.
    Empty,
    /// Ask again. The answer leaves no row and no text on a screen. The hint stands only in the requests, as a new
    /// paragraph at the end of their last message, until the next answer comes.
    AskAgain {
        hint: &'static str,
        /// The person reads this only if the turn fails.
        note: &'static str,
    },
    /// The answer becomes a row with the finish reason `incomplete`, which the person reads as a text between the tools.
    /// The nudge is the next row, from the user. The chat keeps both.
    GoOn { nudge: &'static str },
    /// The turn ends without another request.
    End(TurnEnd),
}

/// The end of a turn that needs no answer of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnEnd {
    /// The answer for the person. It can be empty.
    pub answer: String,
    /// The text of the new last row, from the assistant.
    pub row: String,
    /// The row stands for the answer of the model, so it has the finish reason and the thoughts of it.
    pub is_answer: bool,
    pub exit_reason: &'static str,
    /// The person reads this at once.
    pub line: Option<&'static str>,
}

/// The model said that it calls a tool, but there is no call. Its answer and the nudge, as a message of the user, are in
/// the next requests of this turn, but never in `state.db`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedCall {
    pub nudge: &'static str,
    /// The person reads this at once.
    pub line: String,
}

/// What the rules remember about one turn.
#[derive(Debug)]
pub struct FinalAnswerRules {
    settings: FinalAnswerSettings,
    /// The text beside the last tools, if they only cleaned up. It is the answer if the model has nothing to add.
    text_beside_tools: Option<String>,
    nudged_after_tools: bool,
    asked_after_summary: bool,
    /// How many texts since the last [`Next::Answer`] were none. Tools between them change nothing.
    nudges: usize,
    /// How many answers in a row had no call, although they promised one.
    dropped_calls: usize,
}

impl FinalAnswerRules {
    #[must_use]
    pub const fn new(settings: FinalAnswerSettings) -> Self {
        Self {
            settings,
            text_beside_tools: None,
            nudged_after_tools: false,
            asked_after_summary: false,
            nudges: 0,
            dropped_calls: 0,
        }
    }

    /// Notes a round of tools that ran. `text` is the one beside the calls, without the blocks of thinking in it, and
    /// `tool_names` are the names in its row. A round whose calls did not
    /// [pass the check](crate::ToolRoundVerdict::passed_check) does not count.
    pub fn after_tool_round<'a>(
        &mut self,
        text: &str,
        tool_names: impl IntoIterator<Item = &'a str>,
    ) {
        let (mut only_cleans_up, mut is_answer) = (true, true);
        for name in tool_names {
            let cleans_up = HOUSEKEEPING_TOOLS.contains(&name);
            only_cleans_up &= cleans_up;
            // The card of this tool waited for the person, so the text beside it was read too.
            is_answer &= cleans_up || name == "setup_beat";
        }
        let text = strip(text);
        let has_text = !text.is_empty() && !is_bare_marker(text);
        if has_text && is_answer {
            self.text_beside_tools = Some(text.to_owned());
        } else if !only_cleans_up {
            self.text_beside_tools = None;
        }
        self.nudged_after_tools = false;
        self.dropped_calls = 0;
    }

    /// Decides about an answer. If it has no text, the turn first uses what it already showed of a cut one.
    ///
    /// `rows` are the last messages of the request, in the form of the chat completions API and with their
    /// `display_kind`: all of this turn, which starts at `turn_start` with the message of the user, and at least five.
    pub fn after_answer(
        &mut self,
        answer: TurnAnswer<'_>,
        rows: &[Value],
        turn_start: usize,
    ) -> Next {
        let text = strip(answer.text);
        if signs::repeats_summary(text) {
            if self.asked_after_summary {
                warn!(target: LOG, "Model repeated the compaction handoff again; treating the reply as empty");
                return self.after_no_text(answer.finish_reason, false, rows);
            }
            self.asked_after_summary = true;
            let length = text.chars().count();
            warn!(target: LOG, "Model answered with the compaction handoff ({length} chars); asking it to reply");
            return Next::AskAgain {
                hint: HANDOFF_HINT,
                note: "↻ Model repeated its compaction summary — asking it to answer",
            };
        }
        if text.is_empty() {
            return self.after_no_text(answer.finish_reason, answer.has_inline_thoughts, rows);
        }
        let may_be_silent = answer.is_part
            || answer.is_promoted
            || rows
                .get(turn_start)
                .is_some_and(|row| machine_kind(row).is_some());
        if !may_be_silent
            && signs::is_silence_marker(text)
            && let Some(text) = self
                .text_beside_tools
                .take_if(|text| !signs::is_silence_marker(text))
        {
            info!(target: LOG, "Silence marker after a written reply: using that reply as the final response");
            return Next::End(TurnEnd::with_earlier_text(text, None));
        }
        let nudge = self.nudge_for(answer, rows, turn_start);
        self.nudges = if nudge.is_some() { self.nudges + 1 } else { 0 };
        nudge.map_or(Next::Answer, |nudge| Next::GoOn { nudge })
    }

    /// Tells the model to go on if its text is no answer.
    fn nudge_for(
        &self,
        TurnAnswer {
            text, is_promoted, ..
        }: TurnAnswer<'_>,
        rows: &[Value],
        turn_start: usize,
    ) -> Option<&'static str> {
        if self.nudges >= MOST_NUDGES {
            return None;
        }
        let number = self.nudges + 1;
        let FinalAnswerSettings {
            stall_guards,
            continues_announcements,
            has_tools,
            ..
        } = self.settings;
        let is_stalled =
            signs::ends_with_announced_work(text) || is_promoted && signs::ends_with_plan(text);
        if stall_guards && has_tools && is_stalled {
            info!(target: LOG,
                "Stall guard: turn ending on trailing continue-intent with no tool calls — re-prompting to act \
                 ({number}/{MOST_NUDGES})"
            );
            return Some(WORK_NUDGE);
        }
        if !continues_announcements {
            return None;
        }
        // The nudges are messages of the user too. So the model gets only one for each fragment after a tool.
        let since_user = rows.iter().rev().take_while(|row| row["role"] != "user");
        let results = since_user.filter(|row| is_tool_result(row)).count();
        let question = rows
            .get(turn_start)
            .map_or(&Value::Null, |row| &row["content"]);
        if stall_guards && results > 0 && signs::is_fragment(text, question) {
            let start: String = text.chars().take(40).collect();
            warn!(target: LOG,
                "Degenerate final: {}-char fragment {} ended the turn after {results} tool result(s) — re-prompting \
                 ({number}/{MOST_NUDGES})",
                text.chars().count(), str_repr(start.as_str())
            );
            return Some(FRAGMENT_NUDGE);
        }
        let has_used_tools = rows.iter().skip(turn_start + 1).any(is_tool_result);
        (has_tools && !has_used_tools && announcement::announces_work(text)).then_some(WORK_NUDGE)
    }

    fn after_no_text(
        &mut self,
        finish_reason: &str,
        has_inline_thoughts: bool,
        rows: &[Value],
    ) -> Next {
        // With this finish reason the model wanted to act, and a retry can bring the call back.
        if finish_reason != "tool_calls"
            && let Some(kind) = unanswered_machine_message(rows)
        {
            info!(target: LOG, "Empty response on a machinery turn ({kind}): ending the turn without a reply");
            return Next::End(TurnEnd {
                answer: String::new(),
                // Without a row, the next message of the person would join the one of the machine.
                row: "[SILENT]".to_owned(),
                is_answer: true,
                exit_reason: "notification_no_reply",
                line: None,
            });
        }
        if let Some(text) = self.text_beside_tools.take() {
            info!(target: LOG, "Empty follow-up after tool calls — using prior turn content as final response");
            let line = "↻ Empty response after tool calls — using earlier content as final answer";
            return Next::End(TurnEnd::with_earlier_text(text, Some(line)));
        }
        if !self.nudged_after_tools
            && !has_inline_thoughts
            && rows.iter().rev().take(5).any(is_tool_result)
        {
            self.nudged_after_tools = true;
            info!(target: LOG, "Empty response after tool calls — nudging model to continue processing");
            return Next::AskAgain {
                hint: EMPTY_AFTER_TOOLS_HINT,
                note: "⚠️ Model returned empty after tool calls — nudging to continue",
            };
        }
        Next::Empty
    }

    /// Asks once more for a call that the finish reason of an [answer](Next::Answer) promises, up to three times in a
    /// row. `None`: the answer ends the turn, and the rows of earlier dropped calls leave the chat.
    pub fn dropped_call(&mut self, finish_reason: &str) -> Option<DroppedCall> {
        if finish_reason != "tool_calls" || self.dropped_calls >= MOST_DROPPED_CALLS {
            self.dropped_calls = 0;
            return None;
        }
        self.dropped_calls += 1;
        let count = format!("{}/{MOST_DROPPED_CALLS}", self.dropped_calls);
        warn!(target: LOG,
            "finish_reason=tool_calls with empty tool_calls array (narration only) — re-prompting to emit the call \
             (retry {count}, model={} provider={})",
            self.settings.model, self.settings.provider
        );
        Some(DroppedCall {
            nudge: DROPPED_CALL_NUDGE,
            line: format!("↻ Model signaled a tool call but sent none — re-prompting ({count})"),
        })
    }
}

impl TurnEnd {
    fn with_earlier_text(text: String, line: Option<&'static str>) -> Self {
        Self {
            row: text.clone(),
            answer: text,
            is_answer: false,
            exit_reason: "fallback_prior_turn_content",
            line,
        }
    }
}

fn is_tool_result(row: &Value) -> bool {
    row["role"] == "tool"
}

fn machine_kind(row: &Value) -> Option<&str> {
    let kind = row["display_kind"].as_str()?;
    MACHINE_MESSAGES.contains(&kind).then_some(kind)
}

/// The kind of the last message, if a machine wrote it and no tool ran after it.
fn unanswered_machine_message(rows: &[Value]) -> Option<&str> {
    let mut rows = rows.iter().rev();
    let last =
        rows.find(|row| ["user", "tool"].contains(&row["role"].as_str().unwrap_or_default()))?;
    machine_kind(last).filter(|_| last["role"] == "user")
}
