//! What the agent gave for a turn, in the words of `OpenAI`: the end of the turn, its items, and the chat to save.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{database::without_tuples, identity::with_ids, turn::turn_start};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, or_python},
    python::{is_true, json_dumps, parse, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Plain, Tuple},
    },
};

const SOUND: &str = "input_audio";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_result_flags",
        &[],
        |call| {
            let end = End::of(&given(call, "result")?);
            Answer::of(&Tuple {
                items: (end.is_complete, end.is_partial, end.is_failed, end.error),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_finish_reason",
        &[],
        |call| {
            let end = End {
                is_complete: call.get("completed")?,
                is_partial: call.get("is_partial")?,
                is_failed: call.get("is_failed")?,
                error: call.get("err_msg")?,
            };
            let is_broken = !call.get::<Value>("agent_error")?.is_null();
            Some(end.reason(is_broken, call.get("budget_exhausted")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_response_status",
        &[],
        |call| {
            let result = given(call, "result")?;
            result.is_object().then(|| status(&result).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._response_messages_turn_start_index",
        &[],
        |call| Box::pin(async move { finish(start(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._build_response_conversation_history",
        &[],
        |call| {
            Box::pin(async move {
                let chat = async {
                    let result = or_python(given(&call, "result"))?;
                    let most: i64 = or_python(call.get("tool_output_max_chars"))?;
                    let start = start(&call).await?;
                    let before = or_python(given(&call, "conversation_history"))?;
                    let before = or_python(before.as_array())?;
                    let message = or_python(given(&call, "user_message"))?;
                    let answer = or_python(given(&call, "final_response"))?;
                    let chat = chat(before, &message, &result, start, &answer);
                    Ok(Plain(capped_tools(chat, most).into()))
                };
                finish(chat.await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._extract_output_items",
        &[],
        |call| {
            Box::pin(async move {
                let items = async {
                    let result = or_python(given(&call, "result"))?;
                    let start = or_python(call.get("start_index"))?;
                    let id: Option<String> = or_python(call.get("response_id"))?;
                    let items = items(&call, &result, start).await?;
                    let items = match id {
                        Some(id) => or_python(with_ids(items, &id))?,
                        None => items,
                    };
                    Ok(Plain(items.into()))
                };
                finish(items.await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._turn_transcript_messages",
        &[],
        |call| Box::pin(async move { finish(transcript(&call).await) }),
    ),
];

/// An argument as JSON has it. `None` is a value that only Python can hold.
fn given(call: &Call, name: &str) -> Option<Value> {
    without_tuples(call.get(name)?)
}

async fn start(call: &Call) -> Result<usize, Halt> {
    let result = or_python(given(call, "result"))?;
    let before = or_python(given(call, "conversation_history"))?;
    let before = or_python(before.as_array())?;
    let message = or_python(given(call, "user_message"))?;
    let whole = json!(Object::argument("result"));
    Ok(turn_start(call, &result, &whole, &message, before).await?)
}

/// How a turn ended.
#[derive(Clone, Debug)]
pub(super) struct End {
    pub(super) is_complete: bool,
    pub(super) is_partial: bool,
    pub(super) is_failed: bool,
    pub(super) error: Value,
}

impl End {
    pub(super) fn of(result: &Value) -> Self {
        let get = |name| result.get(name);
        let is = |name| get(name).is_some_and(is_true);
        Self {
            is_complete: !is("interrupted") && get("completed").is_none_or(is_true),
            is_partial: is("partial"),
            is_failed: is("failed"),
            error: get("error").cloned().unwrap_or_default(),
        }
    }

    /// The `finish_reason`. `is_broken` is an agent that gave no result.
    pub(super) fn reason(&self, is_broken: bool, is_out_of_steps: bool) -> &'static str {
        let is_cut = || str_of(&self.error).to_lowercase().contains("truncat");
        let has_error = is_true(&self.error);
        if self.is_partial && has_error && is_cut() {
            "length"
        } else if is_broken || self.is_failed || (!self.is_complete && has_error) {
            "error"
        } else if is_out_of_steps {
            // The agent wrote its own last words, so the answer is of use.
            "length"
        } else if self.is_complete {
            "stop"
        } else {
            "cancelled"
        }
    }

    /// More about a turn that did not end well.
    /// `gateway.platforms.api_server_openai_routes:_hermes_extras` of Hermes.
    pub(super) fn details(&self, error: &Value, reason: &str, is_out_of_steps: bool) -> Value {
        let code = match reason {
            "length" if is_out_of_steps => "iteration_budget_exhausted",
            "length" => "output_truncated",
            _ => "agent_error",
        };
        json!({
            "completed": self.is_complete, "partial": self.is_partial, "failed": self.is_failed, "error": error,
            "error_code": code,
        })
    }
}

/// Whether the agent used all steps that it may take.
/// `gateway.platforms.api_server_openai_routes:_budget_exhausted` of Hermes.
pub(super) fn is_out_of_steps(result: &Value) -> bool {
    let reason = result
        .get("turn_exit_reason")
        .filter(|reason| is_true(reason));
    let reason = reason.map_or_default(str_of);
    ["budget_exhausted", "max_iterations_reached("]
        .iter()
        .any(|start| reason.starts_with(start))
}

pub(super) fn status(result: &Value) -> &'static str {
    let is = |name| result.get(name).is_some_and(is_true);
    if is("interrupted") {
        "cancelled"
    } else if is("failed") || is("error") {
        "failed"
    } else if result.get("completed") == Some(&Value::Bool(false)) {
        "incomplete"
    } else {
        "completed"
    }
}

/// What a plugin changed in the answer after the client got it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change<'a> {
    Nothing,
    /// More text at the end.
    More(&'a str),
    /// Another text.
    Other(&'a str),
}

/// `gateway.platforms.api_server_openai_routes:_post_stream_transform` of Hermes.
pub(super) fn change(result: &Value) -> Change<'_> {
    if !result.get("response_transformed").is_some_and(is_true) {
        return Change::Nothing;
    }
    let text = |name| result.get(name).and_then(Value::as_str).unwrap_or_default();
    let [answer, before] = ["final_response", "pre_transform_response"].map(text);
    let more = answer.strip_prefix(before).filter(|_| !before.is_empty());
    match more.map_or(Change::Other(answer), Change::More) {
        Change::More("") | Change::Other("") => Change::Nothing,
        change => change,
    }
}

/// `gateway.platforms.api_server_openai_routes:_message_item` of Hermes.
pub(super) fn message_item(text: impl Into<Value>) -> Map<String, Value> {
    let part = json!({"type": "output_text", "text": text.into()});
    let item = json!({"type": "message", "role": "assistant", "content": [part]});
    fields(item)
}

pub(super) fn fields(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// `text[:most]`, and how much is missing.
/// `gateway.platforms.api_server_openai_routes:_cap_text` of Hermes.
fn cut(text: &str, most: usize) -> String {
    let start: String = text.chars().take(most).collect();
    format!("{start}...[{} more chars]", text.chars().count() - most)
}

fn is_longer(text: &str, most: usize) -> bool {
    text.len() > most && text.chars().count() > most
}

/// Cuts the long answers of tools in a chat to save. `most` is 0 for a chat with all of it.
/// `gateway.platforms.api_server_openai_routes:_cap_history_tool_outputs` of Hermes.
pub(super) fn capped_tools(mut chat: Vec<Value>, most: i64) -> Vec<Value> {
    let Some(most) = usize::try_from(most).ok().filter(|most| *most > 0) else {
        return chat;
    };
    for message in &mut chat {
        let is_tool = message.get("role").is_some_and(|role| role == "tool");
        if is_tool {
            if let Some(Value::String(text)) = message.get_mut("content")
                && is_longer(text, most)
            {
                *text = cut(text, most);
            }
            continue;
        }
        let is_agent = message.get("role").is_some_and(|role| role == "assistant");
        let Some(Value::Array(calls)) = message.get_mut("tool_calls").filter(|_| is_agent) else {
            continue;
        };
        for call in calls {
            let wishes = call.pointer_mut("/function/arguments");
            if let Some(Value::String(text)) = wishes
                && is_longer(text, most)
                && let Ok(Value::Object(mut wishes)) = parse(text)
            {
                for (_, wish) in &mut wishes {
                    if let Value::String(wish) = wish
                        && is_longer(wish, most)
                    {
                        *wish = cut(wish, most);
                    }
                }
                *text = json_dumps(&wishes).unwrap_or_default();
            }
        }
    }
    chat
}

/// Cuts the items of tools for the last event. The client had all of them before.
/// `gateway.platforms.api_server_openai_routes:_trim_tool_items` of Hermes.
pub(super) fn short_items(mut items: Vec<Value>) -> Vec<Value> {
    const LONG: [&str; 5] = ["content", "query", "pattern", "old_string", "new_string"];
    for item in &mut items {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind == "function_call" {
            let wishes = match item.get("arguments") {
                Some(Value::String(text)) => parse(text).ok(),
                Some(other) => Some(other.clone()),
                None => Some(json!({})),
            };
            let Some(Value::Object(mut wishes)) = wishes else {
                continue;
            };
            for name in LONG {
                if let Some(Value::String(text)) = wishes.get_mut(name)
                    && is_longer(text, 500)
                {
                    let count = text.chars().count();
                    *text = format!("[{count} chars — truncated for response.completed]");
                }
            }
            if let Ok(text) = json_dumps(&wishes) {
                item["arguments"] = text.into();
            }
        } else if kind == "function_call_output"
            && let Some(Value::Array(parts)) = item.get_mut("output")
            && let Some(first) = parts.first_mut()
            && first.get("type").is_some_and(|kind| kind == "input_text")
            && let Some(Value::String(text)) = first.get_mut("text")
            && is_longer(text, 1000)
        {
            *text = cut(text, 500);
            parts.truncate(1);
        }
    }
    items
}

/// The chat without the sounds in it. A sound can be very large, and the model answered it already.
pub(super) fn without_sounds(mut chat: Vec<Value>) -> Vec<Value> {
    let is_sound = |part: &Value| part.get("type").is_some_and(|kind| kind == SOUND);
    for message in &mut chat {
        for name in ["content", "api_content"] {
            if let Some(Value::Array(parts)) = message.get_mut(name) {
                for part in parts.iter_mut().filter(|part| is_sound(part)) {
                    let text = "[audio omitted: not kept after the request settled]";
                    *part = json!({"type": "text", "text": text});
                }
            }
        }
    }
    chat
}

/// The messages in the result of the agent.
fn messages(result: &Value) -> &[Value] {
    let messages = result.get("messages").and_then(Value::as_array);
    messages.map_or_default(Vec::as_slice)
}

/// The whole chat after a turn. `start` is the place of the turn in the messages of the agent.
pub(super) fn chat(
    before: &[Value],
    message: &Value,
    result: &Value,
    start: usize,
    answer: &Value,
) -> Vec<Value> {
    let new = messages(result);
    // The agent made a short form of the chat, or it gives the whole chat.
    if !new.is_empty() && (start > 0 || result.get("_compressed").is_some_and(is_true)) {
        return without_sounds(new.to_vec());
    }
    let mut chat = before.to_vec();
    let own = result.get("_turn_user_row").filter(|row| row.is_object());
    let own = own.cloned();
    chat.push(own.unwrap_or_else(|| json!({"role": "user", "content": message})));
    if new.is_empty() {
        chat.push(json!({"role": "assistant", "content": answer}));
    } else {
        chat.extend_from_slice(new);
    }
    without_sounds(chat)
}

pub(super) fn new_id(start: &str) -> String {
    let id = Uuid::new_v4().simple().to_string();
    format!("{start}_{}", &id[..24])
}

/// What the model thought before a message.
fn thoughts(message: &Value) -> Option<&str> {
    let is_agent = message.get("role").is_some_and(|role| role == "assistant");
    let thoughts = message.get("reasoning").filter(|_| is_agent)?.as_str()?;
    (!strip(thoughts).is_empty()).then_some(thoughts)
}

/// All thoughts of the model in this turn.
pub(super) fn all_thoughts(result: &Value, start: usize) -> String {
    let thoughts = messages(result).iter().skip(start).filter_map(thoughts);
    thoughts.collect::<Vec<_>>().join("\n\n")
}

/// The items of a turn: thoughts, calls of tools with their answers, and the text at the end.
pub(super) async fn items(
    call: &Call,
    result: &Value,
    start: usize,
) -> Result<Vec<Value>, HermesError> {
    let mut items = Vec::new();
    for message in messages(result).iter().skip(start) {
        let get = |name| message.get(name).cloned().unwrap_or_else(|| "".into());
        if let Some(text) = thoughts(message) {
            items.push(json!({
                "id": new_id("rs"), "type": "reasoning", "status": "completed",
                "summary": [{"type": "summary_text", "text": text}],
            }));
        }
        let role = message.get("role").and_then(Value::as_str);
        if role == Some("assistant") {
            let calls = message.get("tool_calls").and_then(Value::as_array);
            for call in calls.into_iter().flatten() {
                let function = |name| call.get("function")?.get(name).cloned();
                // Hermes ran the tool already. The client only shows it.
                items.push(json!({
                    "id": new_id("fc"), "type": "function_call", "status": "completed",
                    "name": function("name").unwrap_or_else(|| "".into()),
                    "arguments": function("arguments").unwrap_or_else(|| "".into()),
                    "call_id": call.get("id").cloned().unwrap_or_else(|| "".into()),
                }));
            }
        } else if role == Some("tool") {
            items.push(json!({
                "id": new_id("fco"), "type": "function_call_output", "status": "completed",
                "call_id": get("tool_call_id"), "output": get("content"),
            }));
        }
    }
    items.push(message_item(last_text(call, result).await?).into());
    Ok(items)
}

/// The text of the answer, or else the error.
pub(super) async fn last_text(call: &Call, result: &Value) -> Result<Value, HermesError> {
    if let Some(text) = result.get("final_response").filter(|text| is_true(text)) {
        return Ok(text.clone());
    }
    let error = result.get("error").cloned();
    let error = error.unwrap_or_else(|| "(No response generated)".into());
    without_secrets(call, &error, None).await.map(Into::into)
}

/// The text of an error for a client.
pub(super) async fn without_secrets(
    call: &Call,
    error: &Value,
    most: Option<usize>,
) -> Result<String, HermesError> {
    let hide = Object::name("gateway.platforms.api_server:_redact_api_error_text");
    let named = most.map_or_else(|| json!({}), |most| json!({"limit": most}));
    call.python(&hide, "", json!([error]), named).await
}

/// The messages of the agent and of its tools in this turn.
async fn transcript(call: &Call) -> Result<Vec<Value>, Halt> {
    let result = or_python(given(call, "result"))?;
    if messages(&result).is_empty() {
        return Ok(Vec::new());
    }
    let start = start(call).await?;
    let mut shown = Vec::new();
    for message in messages(&result).iter().skip(start) {
        let role = message.get("role").and_then(Value::as_str);
        if !matches!(role, Some("assistant" | "tool")) {
            continue;
        }
        let show = "gateway.platforms.api_server:APIServerAdapter._message_response";
        let message: Value = ask(call, show, json!([Plain(message.clone())])).await?;
        // A message that Hermes only needs for itself is hidden.
        if message
            .get("display_kind")
            .is_none_or(|kind| kind != "hidden")
        {
            shown.push(message);
        }
    }
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_turn_has_a_reason() {
        let reason = |result: Value| End::of(&result).reason(false, is_out_of_steps(&result));
        assert_eq!(reason(json!({})), "stop");
        assert_eq!(reason(json!({"interrupted": true})), "cancelled");
        assert_eq!(
            reason(json!({"partial": true, "error": "Output was TRUNCATED"})),
            "length"
        );
        assert_eq!(reason(json!({"completed": false, "error": "x"})), "error");
        let steps = json!({"completed": false, "turn_exit_reason": "max_iterations_reached(5)"});
        assert_eq!(reason(steps), "length");
        assert_eq!(End::of(&json!({})).reason(true, false), "error");
    }

    #[test]
    fn a_plugin_can_add_to_the_answer_or_replace_it() {
        let result = |before: &str| json!({"response_transformed": true, "final_response": "a b", "pre_transform_response": before});
        assert_eq!(change(&result("a")), Change::More(" b"));
        assert_eq!(change(&result("a b")), Change::Nothing);
        assert_eq!(change(&result("c")), Change::Other("a b"));
        assert_eq!(change(&result("")), Change::Other("a b"));
        assert_eq!(change(&json!({"final_response": "a"})), Change::Nothing);
    }

    #[test]
    fn a_long_answer_of_a_tool_is_cut_in_a_copy_only() {
        let wishes = json!({"text": "aaaaaa", "count": 1}).to_string();
        let chat = vec![
            json!({"role": "user", "content": "aaaaaa"}),
            json!({"role": "tool", "content": "äöüäöü"}),
            json!({"role": "assistant", "tool_calls": [{"function": {"arguments": wishes}}]}),
        ];
        let cut = capped_tools(chat.clone(), 4);
        assert_eq!(cut[0], chat[0]);
        assert_eq!(cut[1]["content"], "äöüä...[2 more chars]");
        let wishes = r#"{"text": "aaaa...[2 more chars]", "count": 1}"#;
        assert_eq!(cut[2]["tool_calls"][0]["function"]["arguments"], wishes);
        assert_eq!(capped_tools(chat.clone(), 0), chat);
    }

    #[test]
    fn a_saved_chat_has_no_sound() {
        let sound =
            json!({"role": "user", "content": [{"type": "input_audio", "input_audio": {}}]});
        let chat = chat(&[sound], &"b".into(), &json!({}), 0, &"c".into());
        assert_eq!(chat.len(), 3);
        assert_eq!(chat[0]["content"][0]["type"], "text");
        assert_eq!(chat[2], json!({"role": "assistant", "content": "c"}));
    }
}
