//! What the model reads about tool calls that a stop or a crash left without a result.
//!
//! These notes exist only in the messages for the model. `state.db` keeps what really happened: a call without a row
//! stays a call without a row, and nothing here is ever saved.
//!
//! Ported from Hermes Agent v1.0.8 `session_rules/recovery.py`, `session_rules/tool_outcomes.py` and
//! `agent/replay_cleanup.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use ferrmes_storage::{call_id, call_id_forms, result_id_forms};
use ferrmes_types::{
    AssistantMessage, Content, Effect, Message, MessageDetails, NewMessage, ProviderJson,
    StoredMessage, Timestamp, ToolCall, ToolCallId, ToolMessage, Wtf8Buf, str_repr,
};
use regex::Regex;
use tracing::{debug, warn};

use crate::{
    batch::wrap_tool_result_output,
    guardrails::tool_may_have_side_effect,
    json_fmt::{compile_regex, is_space, json_loads, strip},
    persistence::normalize_tool_call_id,
    results::is_truthy_value,
    traits::ToolOutput,
};

/// The notes for a call without a result (`DANGLING_NOTICES`).
pub const UNKNOWN_EFFECT: &str = "[Orphan recovery: this tool may have executed before ferrmes stopped; its effect is \
    UNKNOWN. Inspect current state before retrying.]";
pub const NO_EFFECT: &str =
    "[Orphan recovery: this read-only tool did not complete and had no effect.]";
/// The notes for a call that an interrupt ended (`_INTERRUPTED_NOTICES`).
pub const INTERRUPTED_UNKNOWN_EFFECT: &str = "[Orphan recovery: interrupted side-effecting tool may have executed; its \
    effect is UNKNOWN. Inspect state before retrying.]";
pub const INTERRUPTED_NO_EFFECT: &str =
    "[Orphan recovery: interrupted read-only tool did not complete.]";

/// The last line of an output that an interrupt cut off.
static INTERRUPT_MARK: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?i)^\[(?:command|execution) interrupted\b[^\n]*\]\s*$"));

/// How long a dangerous confirmation holds, in seconds (`_DANGEROUS_CONFIRMATION_EXPIRY_SECONDS`).
const CONFIRMATION_LIFETIME: f64 = 60.0;
/// Words that allow the model something that nobody can take back (`_DANGEROUS_CONFIRMATION_PATTERNS`).
const DANGEROUS_CONFIRMATIONS: [&str; 11] = [
    "confirm forced restart",
    "confirm forced reboot",
    "confirm shutdown",
    "confirm reboot",
    "confirm power off",
    "yes, delete everything",
    "confirm wipe",
    "confirm factory reset",
    "確認強制重開機",
    "確認強制重開",
    "確認重啟",
];
/// Stands in the place of such words (`_EXPIRED_CONFIRMATION_SENTINEL`).
const EXPIRED_CONFIRMATION: &str = "[A high-risk confirmation previously given here has EXPIRED and must not be acted on. \
    Ask the user to re-confirm explicitly before performing any destructive action.]";

/// A message of a chat on its way to the model.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayMessage {
    pub body: Message,
    pub timestamp: Option<Timestamp>,
    pub details: MessageDetails,
    pub source: ReplaySource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplaySource {
    /// The message is in `state.db`.
    Saved,
    /// The message is new and still waits for its row.
    New,
    /// A note of this module. It must never get a row.
    Note,
}

impl From<StoredMessage> for ReplayMessage {
    fn from(message: StoredMessage) -> Self {
        Self {
            body: message.body,
            timestamp: message.timestamp,
            details: message.details,
            source: ReplaySource::Saved,
        }
    }
}

impl From<NewMessage> for ReplayMessage {
    fn from(message: NewMessage) -> Self {
        Self {
            body: message.body,
            timestamp: message.timestamp,
            details: message.details,
            source: ReplaySource::New,
        }
    }
}

impl ReplayMessage {
    fn note(result: ToolMessage) -> Self {
        Self {
            body: result.into(),
            timestamp: None,
            details: MessageDetails::default(),
            source: ReplaySource::Note,
        }
    }

    fn answer(&self) -> Option<&AssistantMessage> {
        match &self.body {
            Message::Assistant(answer) if !answer.tool_calls.is_empty() => Some(answer),
            _ => None,
        }
    }

    fn result(&self) -> Option<&ToolMessage> {
        match &self.body {
            Message::Tool(result) => Some(result),
            _ => None,
        }
    }

    /// Each text by which this result can name its call.
    fn result_ids(&self) -> impl Iterator<Item = Wtf8Buf> {
        let id = self.result().and_then(|result| result.call_id.as_ref());
        id.into_iter().flat_map(|id| {
            result_id_forms(id)
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
    }
}

/// Repairs an older chat before it goes to the model: [`strip_interrupted_tool_rounds`], then
/// [`answer_unanswered_last_calls`] (`sanitize_replay_history`). Use it only for the messages before the running turn.
#[must_use]
pub fn sanitize_replay_history(messages: Vec<ReplayMessage>) -> Vec<ReplayMessage> {
    answer_unanswered_last_calls(strip_interrupted_tool_rounds(messages))
}

/// Replaces each dangerous confirmation that is older than a minute. After a new start of the program, the model could
/// take an old one for a new one (`strip_stale_dangerous_confirmations`). `now` is the time at which the turn began. A
/// message without a time stays as it is.
#[must_use]
pub fn expire_dangerous_confirmations(
    mut messages: Vec<ReplayMessage>,
    now: Timestamp,
) -> Vec<ReplayMessage> {
    for message in &mut messages {
        let (Message::User(question), Some(time)) = (&mut message.body, message.timestamp) else {
            continue;
        };
        let Content::Text(text) = &question.content else {
            continue;
        };
        let words = text.to_lowercase();
        if !DANGEROUS_CONFIRMATIONS
            .iter()
            .any(|dangerous| words.contains(dangerous))
        {
            continue;
        }
        let age = if time.is_trusted() {
            now.as_secs_f64() - time.as_secs_f64()
        } else {
            f64::INFINITY
        };
        if (0.0..=CONFIRMATION_LIFETIME).contains(&age) {
            continue;
        }
        let start: String = text.chars().take(80).collect();
        debug!(
            target: "agent.replay_cleanup",
            "Redacting stale dangerous-confirmation text in user message (age={age:.1}s, expiry={CONFIRMATION_LIFETIME:.1}s): {}",
            str_repr(start.as_str())
        );
        question.content = Content::Text(EXPIRED_CONFIRMATION.to_owned());
        message.details.api_content = None;
    }
    messages
}

/// Takes out each round that an interrupt cut off, because the model would start its calls again. A round with a tool
/// that can change something stays, and a note replaces its cut results: the change may have happened
/// (`strip_interrupted_tool_tails`).
#[must_use]
pub fn strip_interrupted_tool_rounds(messages: Vec<ReplayMessage>) -> Vec<ReplayMessage> {
    let mut kept = Vec::with_capacity(messages.len());
    let mut rest = messages.into_iter().peekable();
    while let Some(mut message) = rest.next() {
        if message.answer().is_none() {
            if message.result().is_some_and(is_interrupted) {
                debug!(target: "agent.replay_cleanup", "Stripping orphan interrupted tool result from replay history");
            } else {
                kept.push(message);
            }
            continue;
        }
        let mut results = Vec::new();
        while let Some(result) = rest.next_if(|next| next.result().is_some()) {
            results.push(result);
        }
        let was_interrupted = results
            .iter()
            .filter_map(ReplayMessage::result)
            .any(is_interrupted);
        if was_interrupted {
            let Message::Assistant(answer) = &mut message.body else {
                continue;
            };
            let calls = &answer.tool_calls;
            if !calls.iter().any(may_change_something) {
                debug!(target: "agent.replay_cleanup", "Stripping interrupted read-only assistant→tool replay block");
                continue;
            }
            let names: HashMap<_, _> = calls
                .iter()
                .map(|call| (raw_id(call), call_name(call)))
                .collect();
            for result in &mut results {
                note_interrupted(result, &names);
            }
        }
        kept.push(message);
        kept.append(&mut results);
    }
    kept
}

fn note_interrupted(result: &mut ReplayMessage, names: &HashMap<Wtf8Buf, String>) {
    let Message::Tool(result) = &mut result.body else {
        return;
    };
    if !is_interrupted(result) {
        return;
    }
    let id = result.call_id.as_ref().map(|id| id.as_wtf8().to_owned());
    let name = names.get(&id.unwrap_or_default());
    let notes = (INTERRUPTED_UNKNOWN_EFFECT, INTERRUPTED_NO_EFFECT);
    let (effect, note) = note_for(name.map_or("", String::as_str), notes);
    result.effect = Some(effect);
    result.content = Content::Text(note.to_owned());
}

/// Handles an answer at the end of a chat whose calls have no result at all. That happens when a tool stopped the
/// program itself, for example `docker restart`, and the model would do it again. Read-only calls go away. If a call
/// can change something, each call gets a note (`strip_dangling_tool_call_tail`).
#[must_use]
pub fn answer_unanswered_last_calls(mut messages: Vec<ReplayMessage>) -> Vec<ReplayMessage> {
    let Some(calls) = messages
        .last()
        .and_then(ReplayMessage::answer)
        .map(|answer| answer.tool_calls.clone())
    else {
        return messages;
    };
    if !calls.iter().any(may_change_something) {
        debug!(target: "agent.replay_cleanup",
            "Stripping dangling unanswered read-only assistant(tool_calls) tail ({} call(s))",
            calls.len()
        );
        messages.pop();
        return messages;
    }
    messages.extend(calls.iter().map(|call| {
        let name = Some(call_name(call)).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| "unknown".to_owned());
        let (effect, note) = note_for(&name, (UNKNOWN_EFFECT, NO_EFFECT));
        let id = raw_id(call);
        let id = match id.as_str() {
            Ok(id) => normalize_tool_call_id(id).to_owned().into(),
            Err(_) => id,
        };
        ReplayMessage::note(ToolMessage {
            content: match wrap_tool_result_output(&name, note.into(), None) {
                ToolOutput::Text(text) => Content::Text(text),
                ToolOutput::Multimodal { text_summary, .. } => Content::Text(text_summary),
            },
            call_id: Some(ToolCallId::from(id)),
            tool_name: Some(name),
            effect: Some(effect),
        })
    }));
    warn!(target: "agent.replay_cleanup", "Recovered dangling side-effecting tool call(s) as UNKNOWN instead of erasing them");
    messages
}

/// Adds a note for each call without a result in a saved round that has only some of its results. Gives the messages
/// and the number of notes (`project_partial_batches`).
///
/// Only a call that can change something gets a note, and only if its id names no other call. Read-only calls and
/// rounds without any result are the work of a later step, which takes such calls out of the request.
#[must_use]
pub fn note_unanswered_calls(messages: Vec<ReplayMessage>) -> (Vec<ReplayMessage>, usize) {
    let mut all = Vec::with_capacity(messages.len());
    let mut count = 0;
    let mut rest = messages.into_iter().peekable();
    while let Some(message) = rest.next() {
        let calls = message
            .answer()
            .filter(|answer| message.source == ReplaySource::Saved && !is_codex_interim(answer))
            .map(|answer| answer.tool_calls.clone());
        all.push(message);
        let Some(calls) = calls else {
            continue;
        };
        let mut results = Vec::new();
        while let Some(result) = rest.next_if(|next| next.result().is_some()) {
            results.push(result);
        }
        let notes = missing_results(&calls, &results);
        if !notes.is_empty() {
            count += notes.len();
            results.extend(notes);
            order_results(&calls, &mut results);
        }
        all.append(&mut results);
    }
    (all, count)
}

fn missing_results(calls: &[ToolCall], results: &[ReplayMessage]) -> Vec<ReplayMessage> {
    let forms: Vec<HashSet<Wtf8Buf>> = calls
        .iter()
        .map(|call| call_id_forms(call).collect())
        .collect();
    let answered: HashSet<_> = results.iter().flat_map(ReplayMessage::result_ids).collect();
    let is_partly_saved = results
        .iter()
        .filter(|result| result.source == ReplaySource::Saved)
        .flat_map(ReplayMessage::result_ids)
        .any(|id| forms.iter().any(|forms| forms.contains(&id)));
    if !is_partly_saved {
        return Vec::new();
    }
    let mut owners = HashMap::<_, usize>::new();
    for form in forms.iter().flatten() {
        *owners.entry(form).or_default() += 1;
    }
    calls
        .iter()
        .zip(&forms)
        .filter(|(_, forms)| forms.is_disjoint(&answered) && forms.iter().all(|id| owners[id] == 1))
        .filter(|(call, _)| may_change_something(call) && !call_name(call).is_empty())
        .filter_map(|(call, _)| call_id(call))
        .map(|id| {
            ReplayMessage::note(ToolMessage {
                content: Content::Text(UNKNOWN_EFFECT.to_owned()),
                call_id: Some(ToolCallId::from(id)),
                tool_name: None,
                effect: Some(Effect::Unknown),
            })
        })
        .collect()
}

/// Puts the results into the order of their calls. One that belongs to no call goes to the end.
fn order_results(calls: &[ToolCall], results: &mut [ReplayMessage]) {
    let mut order = HashMap::new();
    for (position, call) in calls.iter().enumerate() {
        order.extend(call_id_forms(call).map(|form| (form, position)));
    }
    results.sort_by_key(|result| {
        let positions = result.result_ids().filter_map(|id| order.get(&id));
        positions.min().copied().unwrap_or(calls.len())
    });
}

/// An unfinished answer of the Responses API. It goes back to the provider as it is.
fn is_codex_interim(answer: &AssistantMessage) -> bool {
    let reasoning = &answer.reasoning;
    has_items(reasoning.codex_reasoning_items.as_ref())
        || has_items(reasoning.codex_message_items.as_ref())
        || answer.finish_reason.as_deref() == Some("incomplete")
}

fn has_items(items: Option<&ProviderJson>) -> bool {
    let text = match items {
        Some(ProviderJson::Value(json)) => json.as_str(),
        Some(ProviderJson::Text(text)) => strip(text),
        None => return false,
    };
    !matches!(text, "" | "null" | "[]" | "{}")
}

/// Whether an interrupt cut off the result. The mark must be the last line: an output that only quotes it is complete.
fn is_interrupted(result: &ToolMessage) -> bool {
    let Content::Text(text) = &result.content else {
        return false;
    };
    is_interrupted_tool_result(text)
}

/// True only when a result has the form of the executor for an interrupt: the mark is the last line of the output.
#[must_use]
pub fn is_interrupted_tool_result(content: &str) -> bool {
    let mut output = content.to_owned();
    if content.trim_start_matches(is_space).starts_with('{') {
        let Ok(envelope) = json_loads(content) else {
            return false;
        };
        // An exit code of zero is a success, as is one that is missing.
        let has_failed = envelope.get("exit_code").is_some_and(|code| {
            is_truthy_value(code) || !(code.is_number() || code.is_boolean() || code.is_null())
        });
        match envelope.get("output").and_then(serde_json::Value::as_str) {
            Some(text) if has_failed => text.clone_into(&mut output),
            _ => return false,
        }
    }
    let output = output.trim_end_matches(is_space);
    INTERRUPT_MARK.is_match(output.rsplit('\n').next().unwrap_or(output))
}

fn note_for(name: &str, notes: (&'static str, &'static str)) -> (Effect, &'static str) {
    if tool_may_have_side_effect(name) {
        (Effect::Unknown, notes.0)
    } else {
        (Effect::Nothing, notes.1)
    }
}

fn may_change_something(call: &ToolCall) -> bool {
    tool_may_have_side_effect(&call_name(call))
}

fn call_name(call: &ToolCall) -> String {
    let function = call.as_json().get("function");
    let name = function.and_then(|function| function.get("name")?.to_text());
    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// The id as the provider wrote it, first the one of the Chat Completions API (`_call_id`).
fn raw_id(call: &ToolCall) -> Wtf8Buf {
    let id = |field| call.as_json().get(field)?.to_text();
    let is_filled = |id: &Wtf8Buf| !id.is_empty();
    id("id")
        .filter(is_filled)
        .or_else(|| id("call_id").filter(is_filled))
        .unwrap_or_default()
}
