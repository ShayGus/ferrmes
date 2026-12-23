//! Where the newest turn starts in the messages of the agent. The agent returns the whole chat.

use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::{Halt, ask, finish, or_python},
    python::{equal, is_true},
    rules::{
        Call, Rule,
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
        |call| Box::pin(async move { finish(turn_start(&call).await) }),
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

/// The place of the first message after the user message of this turn.
async fn turn_start(call: &Call) -> Result<usize, Halt> {
    let Plain(result) = or_python(call.get("result"))?;
    let messages = match result.get("messages") {
        Some(Value::Array(messages)) if !messages.is_empty() => messages,
        _ => return Ok(0),
    };
    let get = |name| result.get(name).is_some_and(is_true);
    if get("_messages_are_turn_suffix") {
        return Ok(0);
    }
    // The agent knows its own message best.
    let [whole, message] = ["result", "user_message"].map(Object::argument);
    let find = "session_rules.results:result_turn_start";
    let Tuple {
        items: (start, user),
    } = ask::<Tuple<(usize, Option<usize>)>>(call, find, json!([whole, message])).await?;
    if user.is_some() || get("current_turn_message_uid") {
        return Ok(start);
    }
    let mut before = values(or_python(call.get("conversation_history"))?);
    let Plain(message) = or_python(call.get("user_message"))?;
    let length = before.len();
    if length > 0 && !starts_with(messages, &before) {
        return Ok(0);
    }
    before.push(json!({"role": "user", "content": message}));
    Ok(if starts_with(messages, &before) {
        length + 1
    } else {
        length
    })
}
