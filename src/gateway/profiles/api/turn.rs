//! Where the newest turn starts in the messages of the agent. The agent returns the whole chat.

use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::ask,
    python::{equal, is_true},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Plain, Tuple},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_turn_boundary:_same_transcript_prefix",
        &[],
        |call| {
            let messages: Vec<Plain> = call.get("agent_messages")?;
            let start: Vec<Plain> = call.get("prefix")?;
            Some(starts_with(&values(messages), &values(start)).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_turn_boundary:response_turn_start_index",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(result) = call.get("result")?;
                let Plain(message) = call.get("user_message")?;
                let before = values(call.get("conversation_history")?);
                let whole = json!(Object::argument("result"));
                let start = turn_start(&call, &result, &whole, &message, &before);
                Some(Answer::result(start.await))
            })
        },
    ),
];

fn values(messages: Vec<Plain>) -> Vec<Value> {
    messages.into_iter().map(|Plain(message)| message).collect()
}

fn field<'a>(message: &'a Map<String, Value>, name: &str) -> &'a Value {
    message.get(name).unwrap_or_default()
}

/// Whether the messages start with these. The agent adds fields such as the time, and they do not count.
fn starts_with(messages: &[Value], start: &[Value]) -> bool {
    let is_same = |(message, expected): (&Value, &Value)| {
        let (Value::Object(message), Value::Object(expected)) = (message, expected) else {
            return equal(message, expected);
        };
        ["role", "content", "tool_calls", "tool_call_id"]
            .into_iter()
            .all(|name| equal(field(message, name), field(expected, name)))
    };
    messages.len() >= start.len() && messages.iter().zip(start).all(is_same)
}

/// The place of the first message after the user message of this turn. `whole` is the result as Python has it.
pub(super) async fn turn_start(
    call: &Call,
    result: &Value,
    whole: &Value,
    message: &Value,
    before: &[Value],
) -> Result<usize, HermesError> {
    let messages = match result.get("messages") {
        Some(Value::Array(messages)) if !messages.is_empty() => messages,
        _ => return Ok(0),
    };
    let get = |name| result.get(name).is_some_and(is_true);
    if get("_messages_are_turn_suffix") {
        return Ok(0);
    }
    // The agent knows its own message best.
    let find = "session_rules.results:result_turn_start";
    let Tuple {
        items: (start, user),
    } = ask::<Tuple<(usize, Option<usize>)>>(call, find, json!([whole, Plain(message.clone())]))
        .await?;
    if user.is_some() || get("current_turn_message_uid") {
        return Ok(start);
    }
    if !before.is_empty() && !starts_with(messages, before) {
        return Ok(0);
    }
    let message = json!({"role": "user", "content": message});
    let next = messages.get(before.len()..).unwrap_or_default();
    let is_there = starts_with(next, &[message]);
    Ok(before.len() + usize::from(is_there))
}
