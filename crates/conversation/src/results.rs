//! `session_rules.results`: what the store keeps of the result of a turn. `agent.persisted_turn_receipt`: which rows of
//! the store a turn made.

use std::collections::HashSet;

use ferrmes_commands::function;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    python::equal,
    rules::{
        Rule,
        live::Live,
        macros::plain,
        values::{Tuple, is_true},
    },
    step::Step,
    turns::{
        content::{Message, field, has, is},
        summary,
        uids::{ABSORBED, row_with, uid_of, uids_of},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "session_rules.results:reanchor_current_turn_user_idx",
        &[],
        |call, messages: Vec<Value>, user_message: Value| {
            last_ask(&messages, &user_message).map_or(json!(-1), |index| json!(index))
        }
    ),
    plain!(
        "session_rules.results:result_turn_start",
        &[],
        |call, value: Message, user_message: Value| {
            Tuple {
                items: start(&value, &user_message),
            }
        }
    ),
    plain!(
        "session_rules.results:without_live_turn_keys",
        &[],
        |call, messages: Vec<Value>| {
            messages
                .into_iter()
                .map(without_live_keys)
                .collect::<Vec<_>>()
        }
    ),
    plain!(
        "session_rules.results:current_turn_user_index",
        &[],
        |call, result: Message, messages: Vec<Value>| { named_ask(&result, &messages) }
    ),
    plain!(
        "session_rules.results:compact_result",
        &[],
        |call, result: Pairs, user_message: Value| { compact(result.into(), &user_message) }
    ),
    plain!(
        "agent.persisted_turn_receipt:committed_row_id",
        &[],
        |call, message: Value| { stored_row(&message) }
    ),
    function!(
        "agent.persisted_turn_receipt:persisted_turn_receipt",
        |call| {
            let turn = Turn {
                messages: call.get("messages")?,
                start: call.get("start")?,
                history: call.get("history")?,
                raw: call.get("raw")?,
                is_complete: call.get::<Value>("status")? == "complete",
                is_unchanged: is_true(&call.get("compression_unchanged")?),
            };
            turn.receipt(&Live::argument(&call, "prefix_row_matches"))
                .await
        }
    ),
];

fn is_steer(message: &Message) -> bool {
    is(message, "display_kind", "steer")
}

/// The place of the ask of this turn: the last row with the same content, or the last one that a person wrote.
fn last_ask(messages: &[Value], ask: &Value) -> Option<usize> {
    let mut last = None;
    for (index, message) in messages.iter().enumerate().rev() {
        let Some(message) = message
            .as_object()
            .filter(|message| is(message, "role", "user"))
        else {
            continue;
        };
        // A `/steer` comes in the middle of a turn, so it starts none.
        if is_steer(message) {
            continue;
        }
        if equal(field(message, "content"), ask) {
            return Some(index);
        }
        let (_, Some(own)) = summary::split(message) else {
            continue;
        };
        if equal(field(&own, "content"), ask) {
            return Some(index);
        }
        last = last.or(Some(index));
    }
    last
}

/// The place that the agent named, if a person wrote that row.
fn named_ask(result: &Message, messages: &[Value]) -> Option<usize> {
    let index = usize::try_from(field(result, "current_turn_user_idx").as_i64()?).ok()?;
    let message = messages.get(index)?.as_object()?;
    (is(message, "role", "user") && !is_steer(message)).then_some(index)
}

/// Where the output of the turn starts, and the row with the ask.
fn start(value: &Message, ask: &Value) -> (usize, Option<usize>) {
    let empty = Vec::new();
    let messages = field(value, "messages").as_array().unwrap_or(&empty);
    // A refusal gives the old history back and no answer.
    if is(value, "failure_reason", "content_policy_blocked") {
        return (messages.len(), None);
    }
    let uid = field(value, "current_turn_message_uid").as_str();
    let Some(uid) = uid.filter(|uid| !uid.is_empty()) else {
        let index = named_ask(value, messages).or_else(|| last_ask(messages, ask));
        return (index.map_or(0, |index| index + 1), index);
    };
    if let Some(index) = row_with(messages, uid) {
        return (index + 1, Some(index));
    }
    // The ask is no longer there. The first row with a number of this turn is the start.
    let issued = field(value, "current_turn_message_uids").as_array();
    let issued: HashSet<_> = issued
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain([uid])
        .collect();
    let is_own = |message: &Value| {
        message.as_object().is_some_and(|message| {
            uid_of(message).is_some_and(|uid| issued.contains(uid))
                || uids_of(field(message, ABSORBED))
                    .iter()
                    .any(|uid| issued.contains(uid.as_str()))
        })
    };
    let first = messages.iter().position(is_own);
    let has_answer = messages
        .last()
        .is_some_and(|last| last["role"] == "assistant");
    (
        first.unwrap_or(messages.len() - usize::from(has_answer)),
        None,
    )
}

fn without_live_keys(mut message: Value) -> Value {
    if let Value::Object(message) = &mut message {
        message.shift_remove("_merged_turn_spans");
        message.shift_remove("_turn_token");
    }
    message
}

/// What `dict(result)` takes: the fields, or an empty list.
#[derive(Deserialize)]
#[serde(untagged)]
enum Pairs {
    Fields(Message),
    None([Value; 0]),
}

impl From<Pairs> for Message {
    fn from(pairs: Pairs) -> Self {
        match pairs {
            Pairs::Fields(fields) => fields,
            Pairs::None([]) => Self::new(),
        }
    }
}

/// The result without the messages of older turns and without the list of tools.
fn compact(mut result: Message, ask: &Value) -> Message {
    let Some(Value::Object(value)) = result.get_mut("result") else {
        return result;
    };
    value.shift_remove("tools");
    let Some(Value::Array(messages)) = value.get("messages") else {
        return result;
    };
    let messages: Vec<_> = messages.iter().cloned().map(without_live_keys).collect();
    value.insert("messages".to_owned(), messages.clone().into());
    if has(value, "_compressed") || has(value, "_messages_are_turn_suffix") {
        return result;
    }
    let (start, index) = start(value, ask);
    value.insert("messages".to_owned(), messages[start..].into());
    let row = index.and_then(|index| messages[index].as_object());
    if let Some(row) = row.filter(|row| has(row, "api_content")) {
        // The ask as the model saw it.
        let row: Message = ["role", "content", "api_content"]
            .map(|name| (name.to_owned(), field(row, name).clone()))
            .into_iter()
            .collect();
        value.insert("_turn_user_row".to_owned(), row.into());
    }
    value.insert("_messages_are_turn_suffix".to_owned(), true.into());
    for name in [
        "current_turn_user_idx",
        "current_turn_message_uid",
        "current_turn_message_uids",
    ] {
        value.shift_remove(name);
    }
    result
}

/// The number of a row that is in the store.
fn stored_row(message: &Value) -> Option<i64> {
    let is_stored = is_true(&message["_db_persisted"]);
    message["_row_id"]
        .as_i64()
        .filter(|id| is_stored && *id > 0)
}

struct Turn {
    messages: Value,
    start: Value,
    history: Vec<Value>,
    raw: Value,
    is_complete: bool,
    /// Whether nothing made the history shorter in this turn.
    is_unchanged: bool,
}

impl Turn {
    /// The rows of the store that the turn made. `matches` says whether an old row is the same as one in the turn.
    async fn receipt(&self, matches: &Live<'_>) -> Step<Option<Value>> {
        let start = self
            .start
            .as_u64()
            .and_then(|start| usize::try_from(start).ok());
        let messages = self.messages.as_array();
        let turn = start.and_then(|start| Some((start, messages?.split_at_checked(start)?)));
        let Some((start, (before, turn))) = turn else {
            return Ok(None);
        };
        let Some(first) = turn.first().filter(|first| first["role"] == "user") else {
            return Ok(None);
        };
        let ask = stored_row(first);
        // The answer is the old history, so there is no new turn.
        if ask.is_some() && self.history.iter().any(|row| stored_row(row) == ask) {
            return Ok(None);
        }
        let rows: Vec<_> = turn.iter().filter_map(stored_row).collect();
        if rows.is_empty() {
            return Ok(None);
        }
        let mut receipt = json!({"row_ids": rows, "complete": false});
        if let Some(ask) = ask {
            receipt["user_row_id"] = ask.into();
        }
        let of_person = |row: &&Value| row["role"] == "user" && row["display_kind"] != "hidden";
        let asks: Option<Vec<_>> = turn.iter().filter(of_person).map(stored_row).collect();
        if let Some(asks) = asks.filter(|asks| !asks.is_empty()) {
            receipt["user_row_ids"] = asks.into();
        }
        let answer = turn.last().filter(|last| {
            self.is_complete
                && last["role"] == "assistant"
                && !is_true(&last["tool_calls"])
                && equal(&last["content"], &self.raw)
        });
        let answer = answer.and_then(stored_row);
        if let Some(answer) = answer {
            receipt["final_assistant_row_id"] = answer.into();
        }
        let mut is_same = start == self.history.len();
        for (old, new) in self.history.iter().zip(before) {
            is_same = is_same
                && matches
                    .call::<Value>("", (old, new))
                    .await
                    .map(|same| is_true(&same))?;
        }
        let asks = turn.iter().filter(|row| row["role"] == "user").count();
        let is_whole = is_same
            && self.is_unchanged
            && rows.len() == turn.len()
            && asks == 1
            && answer.is_some();
        receipt["complete"] = is_whole.into();
        Ok(Some(receipt))
    }
}
