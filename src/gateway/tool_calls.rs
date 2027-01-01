//! The tool calls of a model: how they come in the parts of a stream, and how a later request shows them to the model.
//!
//! The rules are those of `agent/chat_completion_helpers_tool_calls.py`, `agent/agent_runtime_helpers.py` and
//! `agent/message_sanitization.py` in Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    iter, mem,
    sync::LazyLock,
};

use ferrmes_redact::python::is_space;
use ferrmes_storage::{call_id_forms, result_id_forms};
use ferrmes_tools::{
    IncomingToolCall, coalesce_tool_call_id,
    json_fmt::{compact_ascii_json, sorted_ascii_json},
    repair_tool_call_arguments,
};
use ferrmes_types::{Json, ToolCall, ToolCallId, Wtf8Buf};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    dialect::{self, Dialect},
    llm::{AnswerKind, Message, Role},
    reasoning::Thoughts,
    repetition,
    text::pattern,
};

/// What the model reads in place of a result that the chat does not have.
const NO_RESULT: &str = "[Result unavailable — see context summary above]";
const NAME_OF_AN_INVALID_CALL: &str = "invalid_tool_call";
const LONGEST_NAME: usize = 64;

/// A part of a call. Servers leave fields out, and some send a number as the id.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct CallPart {
    index: Value,
    id: Value,
    function: Option<FunctionPart>,
    extra_content: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FunctionPart {
    name: Value,
    arguments: Value,
    thought_signature: Value,
}

/// The calls that a stream brought until now.
#[derive(Debug, Default)]
pub(super) struct Calls {
    slots: BTreeMap<i64, Slot>,
    /// The state of each number that the server gives to a call.
    numbers: HashMap<i64, Number>,
}

#[derive(Debug)]
struct Number {
    slot: i64,
    last_id: Option<String>,
}

#[derive(Debug, Default)]
struct Slot {
    call: IncomingToolCall,
    scan: Scan,
}

/// What the arguments look like at their end. It reads each letter once.
#[derive(Debug, Default)]
struct Scan {
    read: usize,
    depth: i64,
    is_in_text: bool,
    is_escaped: bool,
    has_begun: bool,
}

impl Slot {
    /// Whether all brackets of the arguments are closed. The arguments can still be wrong JSON.
    fn is_closed(&mut self) -> bool {
        let scan = &mut self.scan;
        for letter in self.call.arguments[scan.read..].chars() {
            match letter {
                _ if scan.is_escaped => scan.is_escaped = false,
                '\\' if scan.is_in_text => scan.is_escaped = true,
                '"' => scan.is_in_text = !scan.is_in_text,
                _ if scan.is_in_text => {}
                '{' | '[' => {
                    scan.depth += 1;
                    scan.has_begun = true;
                }
                '}' | ']' => scan.depth -= 1,
                _ => {}
            }
        }
        scan.read = self.call.arguments.len();
        scan.has_begun && scan.depth == 0 && !scan.is_in_text
    }
}

/// The calls of a complete answer.
#[derive(Debug, Default)]
pub(super) struct Assembled {
    pub(super) calls: Vec<IncomingToolCall>,
    /// The arguments of a call are not complete, so no call may run.
    pub(super) is_cut: bool,
}

impl Calls {
    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Adds a part. Returns the name of a call the first time that it is known.
    ///
    /// Ollama gives the number 0 to each call and only another id. LM Studio and Kimi send another id with each part of
    /// one call. So an id begins a call only together with a name, and with the same name only after the arguments of
    /// the call before it are closed.
    pub(super) fn add(&mut self, part: CallPart) -> Option<&str> {
        let number = part.index.as_i64().unwrap_or_default();
        let id = match part.id {
            Value::String(id) => id,
            Value::Number(id) => id.to_string(),
            _ => String::new(),
        };
        let function = part.function.unwrap_or_default();
        let name = function.name.as_str().filter(|name| !name.is_empty());
        let next = self.slots.last_key_value().map_or(0, |(last, _)| last + 1);
        let state = self.numbers.entry(number).or_insert(Number {
            slot: number,
            last_id: None,
        });
        if !id.is_empty() {
            let is_new = state.last_id.as_ref().is_some_and(|last| *last != id);
            let begins = |slot: &mut Slot| {
                name.is_some_and(|name| slot.call.name != name || slot.is_closed())
            };
            if is_new && self.slots.get_mut(&state.slot).is_none_or(begins) {
                state.slot = next;
            }
            state.last_id = Some(id.clone());
        }
        let slot = self.slots.entry(state.slot).or_default();
        let call = &mut slot.call;
        let was_named = !call.name.is_empty();
        if !id.is_empty() {
            call.id = id;
        }
        if let Some(name) = name {
            // Some servers send the whole name in each part.
            name.clone_into(&mut call.name);
        }
        call.arguments += function.arguments.as_str().unwrap_or_default();
        if let Some(signature) = function
            .thought_signature
            .as_str()
            .filter(|text| !text.is_empty())
        {
            call.thought_signature = Some(signature.to_owned());
        }
        if part.extra_content.is_some() {
            call.extra_content = part.extra_content;
        }
        (!was_named && !call.name.is_empty()).then_some(&call.name)
    }

    pub(super) fn names(&self) -> Vec<String> {
        let names = self.slots.values().map(|slot| slot.call.name.as_str());
        names
            .map(|name| if name.is_empty() { "?" } else { name }.to_owned())
            .collect()
    }

    /// The calls at the end of the stream. `has_reason` says whether the server gave a reason for the end.
    ///
    /// Without a reason the stream broke off. Closed brackets would then make correct JSON that has not each value, so
    /// such arguments get no repair.
    pub(super) fn finish(self, has_reason: bool) -> Assembled {
        let mut is_cut = false;
        let calls = self.slots.into_values().map(|Slot { mut call, .. }| {
            let name = if call.name.is_empty() { "?" } else { &call.name };
            if call.arguments.trim().is_empty() {
                is_cut |= !has_reason;
                return call;
            }
            if Json::parse(&call.arguments).is_err() {
                let repaired = has_reason.then(|| repair_tool_call_arguments(&call.arguments, name));
                match repaired.filter(|arguments| arguments != "{}") {
                    Some(arguments) => call.arguments = arguments,
                    None => is_cut = true,
                }
            }
            if !has_reason && repetition::fills(&call.arguments) {
                tracing::warn!(
                    target: "agent.chat_completion_helpers",
                    parent: None,
                    "Tool call '{}' has repetition-dominated arguments without a finish_reason; treating as a dropped \
                     tool call.",
                    if call.name.is_empty() { "?" } else { &call.name }
                );
                is_cut = true;
            }
            call
        });
        let calls = calls.collect();
        Assembled { calls, is_cut }
    }
}

/// The calls of an answer that came at once.
pub(super) fn of_whole_answer(parts: Vec<CallPart>) -> Vec<IncomingToolCall> {
    let calls = parts.into_iter().filter_map(|part| {
        let function = part.function?;
        Some(IncomingToolCall {
            id: match part.id {
                Value::String(id) => id,
                Value::Number(id) => id.to_string(),
                _ => String::new(),
            },
            name: function.name.as_str()?.to_owned(),
            arguments: ferrmes_tools::arguments_text(function.arguments),
            extra_content: part.extra_content,
            thought_signature: function.thought_signature.as_str().map(str::to_owned),
            ..IncomingToolCall::default()
        })
    });
    calls.collect()
}

/// Each call gets exactly one result, and it stands directly after the call. The chat itself does not change.
pub(super) fn repair(mut messages: Vec<Message>) -> Vec<Message> {
    messages.iter_mut().for_each(correct_names);
    drop_repeated_ids(pair(messages))
}

/// Leaves out each result without a call and each call without a result directly after it, also if the result comes later.
/// An answer that has nothing else goes too.
///
/// Hermes: `drop_stray_tool_results` and `prune_unanswered_tool_calls` in `session_rules/tool_result_order.py`.
pub(super) fn keep_pairs(messages: Vec<Message>) -> Vec<Message> {
    let mut chat = Vec::with_capacity(messages.len());
    let mut messages = messages.into_iter().peekable();
    let mut before = None;
    loop {
        let mut open = before.as_ref().map_or_default(own_forms);
        let results = iter::from_fn(|| messages.next_if(|next| next.role == Role::Tool));
        let results: Vec<_> = results
            .filter(|result| takes_result(&mut open, result))
            .collect();
        if let Some(mut message) = before
            && drop_unanswered(&mut message, &results)
        {
            chat.push(message);
        }
        chat.extend(results);
        before = messages.next();
        if before.is_none() {
            return chat;
        }
    }
}

/// The forms of the id of each call. Only the first call with a form has it.
fn own_forms(message: &Message) -> Vec<HashSet<Wtf8Buf>> {
    let mut known = HashSet::new();
    let calls = calls_of(message).iter().map(|call| {
        let forms = forms(call).into_iter();
        forms.filter(|form| known.insert(form.clone())).collect()
    });
    calls.collect()
}

/// Whether a result stays. It takes the first call that it can belong to out of `open`. One without an id always stays.
fn takes_result(open: &mut Vec<HashSet<Wtf8Buf>>, result: &Message) -> bool {
    let answered = answered_forms(result);
    let call = open.iter().position(|forms| !forms.is_disjoint(&answered));
    if let Some(call) = call {
        open.remove(call);
    }
    call.is_some() || answered.is_empty()
}

/// Takes the calls without a result out of an answer. Returns whether the answer still says something.
fn drop_unanswered(answer: &mut Message, results: &[Message]) -> bool {
    let Some(Value::Array(calls)) = answer.of_tools.get_mut("tool_calls") else {
        return true;
    };
    let count = calls.len();
    if answer.kind != AnswerKind::Interim {
        let answered: HashSet<_> = results.iter().flat_map(answered_forms).collect();
        calls.retain(|call| !forms(call).is_disjoint(&answered));
    }
    if calls.len() == count || !calls.is_empty() {
        return true;
    }
    answer.of_tools.remove("tool_calls");
    let thoughts = answer.thoughts.as_deref();
    !answer.stored.trim_matches(is_space).is_empty() || thoughts.is_some_and(Thoughts::has_payload)
}

/// Puts the results after each answer into the order of its calls. They stay as they are if one of them does not belong to
/// exactly one call.
///
/// `state.db` has the results of calls beside each other in the order in which they ended. A server keeps the part of a
/// chat that it already read, so a later program must give the model the order of the first request again.
///
/// Hermes: `order_tool_results_by_call` in `session_rules/tool_result_order.py`.
pub(super) fn order_results<T>(chat: &mut [T], message_of: impl Fn(&T) -> &Message) {
    let mut rest = chat;
    while let Some((answer, after)) = rest.split_first_mut() {
        let is_result = |one: &T| message_of(one).role == Role::Tool;
        let count = after.iter().take_while(|one| is_result(one)).count();
        let (results, next) = after.split_at_mut(count);
        rest = next;
        if results.len() < 2 {
            continue;
        }
        let calls: Vec<_> = calls_of(message_of(answer)).iter().map(forms).collect();
        let place_of = |result: &T| {
            let answered = answered_forms(message_of(result));
            let mut calls = calls.iter();
            let place = calls.position(|forms| !forms.is_disjoint(&answered))?;
            calls
                .all(|forms| forms.is_disjoint(&answered))
                .then_some(place)
        };
        let places: Option<HashSet<_>> = results.iter().map(place_of).collect();
        if places.is_some_and(|places| places.len() == results.len()) {
            results.sort_by_cached_key(place_of);
        }
    }
}

/// Gives the message the form that the server takes. The same message always gets the same bytes, because servers keep
/// the part of a chat that they already read.
pub(super) fn write_for(message: &mut Message, dialect: Dialect) {
    let content = message.content.trim();
    if content.len() != message.content.len() {
        message.content = content.into();
    }
    if let Some(Value::Array(calls)) = message.of_tools.get_mut("tool_calls") {
        for call in calls {
            *call = call_for(mem::take(call), dialect);
        }
    }
    if dialect.has_short_ids
        && let Some(Value::String(id)) = message.of_tools.get_mut("tool_call_id")
    {
        let of_call = coalesce_tool_call_id(None, Some(id));
        if !of_call.is_empty() {
            *id = dialect::short_id(&of_call);
        }
    }
}

fn calls_of(message: &Message) -> &[Value] {
    let calls = message.of_tools.get("tool_calls");
    calls.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn forms(call: &Value) -> HashSet<Wtf8Buf> {
    call_id_forms(&ToolCall::from(call.clone())).collect()
}

fn answered_forms(message: &Message) -> HashSet<Wtf8Buf> {
    let id = message.of_tools.get("tool_call_id").and_then(Value::as_str);
    let id = ToolCallId::from(id.unwrap_or_default());
    result_id_forms(&id).map(ToOwned::to_owned).collect()
}

/// Gives each call a name that the servers take. One stored call with another name would make a strict server refuse
/// each later request of the chat.
fn correct_names(message: &mut Message) {
    let Some(Value::Array(calls)) = message.of_tools.get_mut("tool_calls") else {
        return;
    };
    for call in calls {
        let name = call["function"]["name"].as_str();
        let correct = correct_name(name.unwrap_or_default());
        if name == Some(&correct) {
            continue;
        }
        tracing::warn!(
            target: "run_agent",
            parent: None,
            "Pre-call sanitizer: repairing tool_call with invalid function.name {:?} -> {correct:?}",
            name.unwrap_or_default().chars().take(80).collect::<String>()
        );
        if !call["function"].is_object() {
            call["function"] = json!({"name": "", "arguments": "{}"});
        }
        call["function"]["name"] = correct.into();
    }
}

fn correct_name(name: &str) -> String {
    static OTHER_LETTERS: LazyLock<Regex> = LazyLock::new(|| pattern("[^A-Za-z0-9_-]"));
    static LINES: LazyLock<Regex> = LazyLock::new(|| pattern("_+"));

    if (1..=LONGEST_NAME).contains(&name.len()) && !OTHER_LETTERS.is_match(name) {
        return name.to_owned();
    }
    let name = OTHER_LETTERS.replace_all(name.trim(), "_");
    let name = LINES.replace_all(&name, "_");
    let name: String = name.trim_matches('_').chars().take(LONGEST_NAME).collect();
    if name.is_empty() {
        NAME_OF_AN_INVALID_CALL.to_owned()
    } else {
        name
    }
}

/// Gives each call without a result a text in its place, and leaves out a result that does not follow its call.
fn pair(messages: Vec<Message>) -> Vec<Message> {
    /// The calls of the last answer that have no result yet, by the first form of their id.
    type Open = BTreeMap<Wtf8Buf, (Value, HashSet<Wtf8Buf>)>;

    fn close(open: &mut Open, paired: &mut Vec<Message>) {
        for (first, (call, _)) in mem::take(open) {
            let id = coalesce_tool_call_id(call["call_id"].as_str(), call["id"].as_str());
            let id = if id.is_empty() {
                first.to_string_lossy().into_owned()
            } else {
                id
            };
            let of_tools = Map::from_iter([("tool_call_id".to_owned(), id.into())]);
            paired.push(Message {
                of_tools,
                ..Message::new(Role::Tool, NO_RESULT)
            });
        }
    }

    let mut paired = Vec::with_capacity(messages.len());
    let mut open = Open::new();
    for message in messages {
        match message.role {
            Role::Tool => {
                let answered = answered_forms(&message);
                let mut calls = open.iter();
                let call = calls.find(|(_, (_, forms))| !forms.is_disjoint(&answered));
                let Some(first) = call.map(|(first, _)| first.clone()) else {
                    continue;
                };
                open.remove(&first);
            }
            Role::Assistant => {
                close(&mut open, &mut paired);
                for call in calls_of(&message) {
                    let forms = forms(call);
                    if let Some(first) = forms.iter().min() {
                        open.insert(first.clone(), (call.clone(), forms));
                    }
                }
            }
            Role::User => close(&mut open, &mut paired),
            Role::System | Role::Developer | Role::Function | Role::Unknown => {}
        }
        paired.push(message);
    }
    close(&mut open, &mut paired);
    paired
}

/// Leaves out a call whose id an open call already has, and a result that no open call waits for.
///
/// llama.cpp gives the same id to each call. So an id can come again after the result of the call before it.
fn drop_repeated_ids(messages: Vec<Message>) -> Vec<Message> {
    let mut open: Vec<HashSet<Wtf8Buf>> = Vec::new();
    let kept = messages.into_iter().filter_map(|mut message| {
        if message.role == Role::Tool {
            let answered = answered_forms(&message);
            let place = open
                .iter()
                .position(|forms| !forms.is_disjoint(&answered))?;
            open.remove(place);
            return Some(message);
        }
        if let Some(Value::Array(calls)) = message.of_tools.get_mut("tool_calls") {
            calls.retain(|call| {
                let forms = forms(call);
                let is_new = open.iter().all(|other| other.is_disjoint(&forms));
                if is_new && !forms.is_empty() {
                    open.push(forms);
                }
                is_new
            });
            if calls.is_empty() {
                message.of_tools.remove("tool_calls");
            }
        }
        Some(message)
    });
    kept.collect()
}

/// The call without what only this program and the Responses API need.
fn call_for(mut call: Value, dialect: Dialect) -> Value {
    let id = coalesce_tool_call_id(call["call_id"].as_str(), call["id"].as_str());
    if let Value::Object(fields) = &mut call {
        fields.shift_remove("call_id");
        fields.shift_remove("response_item_id");
        if let Some(Value::Object(function)) = fields.get_mut("function") {
            // `_strip_function_signature` of Hermes: only the servers of a plugin take it back.
            function.shift_remove("thought_signature");
        }
        let signs = |extra: &Value| {
            let direct = &extra["thought_signature"];
            let signature = if direct.is_null() {
                &extra["google"]["thought_signature"]
            } else {
                direct
            };
            signature
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
        };
        let extra = fields.get("extra_content");
        if extra.is_some_and(|extra| !(dialect.keeps_signatures && signs(extra))) {
            fields.shift_remove("extra_content");
        }
        if dialect.has_short_ids && !id.is_empty() {
            fields.insert("id".to_owned(), dialect::short_id(&id).into());
        }
    }
    let name = call["function"]["name"].as_str().unwrap_or("?");
    if let Some(arguments) = call["function"]["arguments"].as_str() {
        call["function"]["arguments"] = match Json::parse(arguments) {
            Ok(arguments) => compact_ascii_json(&sorted_ascii_json(&arguments)),
            Err(_) => repair_tool_call_arguments(arguments, name),
        }
        .into();
    }
    call
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::from_value;

    fn message(role: Role, of_tools: Value) -> Message {
        Message {
            of_tools: from_value(of_tools).unwrap(),
            ..Message::new(role, "")
        }
    }

    /// The order of results by the id of their call. The cases are those of Hermes for `order_tool_results_by_call`, in
    /// `tests/agent/test_parallel_tool_incremental_persistence.py` (MIT, see `test-kit/HERMES-LICENSE`).
    #[test]
    fn results_get_the_order_of_their_calls() {
        let ordered = |calls: &[Value], results: &[&str]| {
            let mut chat = vec![message(Role::Assistant, json!({"tool_calls": calls}))];
            // A result without an id stands for a message of the user.
            chat.extend(results.iter().map(|id| match *id {
                "" => Message::new(Role::User, "steer"),
                id => message(Role::Tool, json!({"tool_call_id": id})),
            }));
            order_results(&mut chat, |message| message);
            let ids = chat[1..].iter().map(|one| match one.role {
                Role::Tool => one.of_tools["tool_call_id"].as_str().unwrap().to_owned(),
                _ => String::new(),
            });
            ids.collect::<Vec<_>>()
        };
        let [a, b, c] = ["a", "b", "c"].map(|id| json!({"id": id}));
        let pair = [a.clone(), b.clone()];
        assert_eq!(ordered(&[a, b, c], &["c", "a", "b"]), ["a", "b", "c"]);
        assert_eq!(
            ordered(&pair, &["b|item-b", "a|item-a"]),
            ["a|item-a", "b|item-b"]
        );
        for stays in [&["b", "zzz"][..], &["b", "b", "a"], &["b"], &["b", "", "a"]] {
            assert_eq!(ordered(&pair, stays), stays);
        }
        let shared = pair.map(|call| json!({"id": call["id"], "response_item_id": "x"}));
        assert_eq!(ordered(&shared, &["b", "x"]), ["b", "x"]);
    }
}
