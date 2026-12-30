//! The notes about tool calls without a result, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The cases are in `hermes/replay.json`. They are the ones of `test_replay_cleanup.py` and some more.
//! `test-kit/tools_rounds_oracle.py` asked the real functions of Hermes.

use std::error::Error;

use ferrmes_tools::replay::{
    ReplayMessage, ReplaySource, answer_unanswered_last_calls, expire_dangerous_confirmations,
    is_interrupted_tool_result, note_unanswered_calls, sanitize_replay_history,
    strip_interrupted_tool_rounds,
};
use ferrmes_types::{
    AssistantMessage, Content, Json, Message, NewMessage, ProviderJson, Reasoning, Timestamp,
    ToolCall, ToolCallId, ToolMessage, UserMessage,
};
use pretty_assertions::assert_eq;
use serde_json::{Map, Value, json};

mod hermes;

use hermes::{Outcome, list, matches_hermes, text};

const REPLAY: &str = include_str!("hermes/replay.json");

fn message(row: &Value) -> Result<ReplayMessage, Box<dyn Error>> {
    let owned = |key: &str| row[key].as_str().map(str::to_owned);
    let items = |key: &str| {
        let items = row.get(key)?.clone();
        Some(ProviderJson::Value(Json::from(items)))
    };
    let content = Content::from(row["content"].clone());
    let body: Message = match text(row, "role")? {
        "user" => UserMessage::new(content).into(),
        "assistant" => AssistantMessage {
            content,
            tool_calls: list(row, "tool_calls")
                .iter()
                .cloned()
                .map(ToolCall::from)
                .collect(),
            reasoning: Reasoning {
                codex_reasoning_items: items("codex_reasoning_items"),
                codex_message_items: items("codex_message_items"),
                ..Reasoning::default()
            },
            finish_reason: owned("finish_reason"),
            token_count: None,
        }
        .into(),
        "tool" => ToolMessage {
            content,
            call_id: owned("tool_call_id").map(ToolCallId::from),
            tool_name: owned("tool_name"),
            effect: owned("effect_disposition").map(Into::into),
        }
        .into(),
        role => return Err(format!("no role {role}").into()),
    };
    let mut message = ReplayMessage::from(NewMessage::from(body));
    if row["_db_persisted"] == json!(true) {
        message.source = ReplaySource::Saved;
    }
    Ok(message)
}

fn content(content: &Content) -> Result<Value, Box<dyn Error>> {
    Ok(match content {
        Content::Empty => Value::Null,
        Content::Text(text) => json!(text),
        Content::Json(json) => serde_json::from_str(json.as_str())?,
        Content::Bytes(_) => return Err("bytes".into()),
    })
}

/// `shown` of the oracle: what the model reads of a message.
fn shown(message: &ReplayMessage) -> Result<Value, Box<dyn Error>> {
    let mut row = Map::new();
    let mut show = |key: &str, value: Value| {
        if !value.is_null() {
            row.insert(key.to_owned(), value);
        }
    };
    match &message.body {
        Message::User(user) => {
            show("role", json!("user"));
            show("content", content(&user.content)?);
        }
        Message::Assistant(answer) => {
            show("role", json!("assistant"));
            show("content", content(&answer.content)?);
            if !answer.tool_calls.is_empty() {
                let calls = answer.tool_calls.iter();
                let calls =
                    calls.map(|call| serde_json::from_str::<Value>(call.as_json().as_str()));
                show("tool_calls", calls.collect::<Result<_, _>>()?);
            }
        }
        Message::Tool(result) => {
            show("role", json!("tool"));
            show("content", content(&result.content)?);
            show(
                "tool_call_id",
                json!(
                    result
                        .call_id
                        .as_ref()
                        .map(|id| id.as_wtf8().to_string_lossy())
                ),
            );
            show("tool_name", json!(result.tool_name));
            show(
                "effect_disposition",
                json!(result.effect.as_ref().map(ferrmes_types::Effect::as_str)),
            );
        }
        body => return Err(format!("no such message: {body:?}").into()),
    }
    Ok(Value::Object(row))
}

fn repaired(list_name: &str, repair: impl Fn(Vec<ReplayMessage>) -> Vec<ReplayMessage>) -> Outcome {
    matches_hermes(REPLAY, list_name, |case| {
        let messages = list(case, "messages").iter().map(message);
        let messages = repair(messages.collect::<Result<_, _>>()?);
        messages.iter().map(shown).collect()
    })
}

/// Hermes: `is_interrupted_tool_result`.
#[test]
fn a_mark_of_an_interrupt_counts_only_as_the_last_line() -> Outcome {
    matches_hermes(REPLAY, "is_interrupted_tool_result", |case| {
        Ok(json!(is_interrupted_tool_result(text(case, "content")?)))
    })
}

/// Hermes: `strip_interrupted_tool_tails`.
#[test]
fn a_stopped_round_goes_away_or_gets_notes() -> Outcome {
    repaired(
        "strip_interrupted_tool_tails",
        strip_interrupted_tool_rounds,
    )
}

/// Hermes: `strip_dangling_tool_call_tail`.
#[test]
fn the_last_calls_without_a_result_go_away_or_get_notes() -> Outcome {
    repaired(
        "strip_dangling_tool_call_tail",
        answer_unanswered_last_calls,
    )
}

/// Hermes: `sanitize_replay_history`.
#[test]
fn an_older_chat_gets_both_repairs() -> Outcome {
    repaired("sanitize_replay_history", sanitize_replay_history)
}

/// Hermes: `strip_stale_dangerous_confirmations`.
#[test]
fn a_dangerous_confirmation_holds_for_one_minute() -> Outcome {
    let time = |value: &Value| value.as_f64().map(Timestamp::from_secs_f64);
    matches_hermes(REPLAY, "strip_stale_dangerous_confirmations", |case| {
        let messages = list(case, "messages").iter().map(|row| {
            let mut message = message(row)?;
            message.timestamp = time(&row["timestamp"]);
            message.details.api_content = row["api_content"].as_str().map(str::to_owned);
            Ok(message)
        });
        let messages = messages.collect::<Result<_, Box<dyn Error>>>()?;
        let now = time(&case["now"]).ok_or("no time")?;
        let messages = expire_dangerous_confirmations(messages, now);
        let shown = messages.iter().map(|message| {
            let mut row = shown(message)?;
            if let Some(text) = &message.details.api_content {
                row["api_content"] = json!(text);
            }
            Ok(row)
        });
        shown.collect()
    })
}

/// Hermes: `project_partial_batches`.
#[test]
fn a_saved_round_with_some_results_gets_notes_for_the_others() -> Outcome {
    repaired("project_partial_batches", |messages| {
        let before = messages.len();
        let (messages, count) = note_unanswered_calls(messages);
        assert_eq!(messages.len(), before + count);
        messages
    })
}

fn chat() -> Result<Vec<ReplayMessage>, Box<dyn Error>> {
    let call = |id: &str| json!({"id": id, "function": {"name": "terminal", "arguments": "{}"}});
    let rows = [
        json!({"role": "assistant", "tool_calls": [call("c1"), call("c2"), call("c3")], "_db_persisted": true}),
        json!({"role": "tool", "tool_call_id": "c1", "content": "[Command interrupted]", "_db_persisted": true}),
        json!({"role": "tool", "tool_call_id": "c3", "content": "new"}),
        json!({"role": "assistant", "tool_calls": [call("c4"), call("c5")]}),
    ];
    rows.iter().map(message).collect()
}

/// Hermes marks a note with `_projected_orphan` and gives it no row. Here the source of a message says the same.
#[test]
fn an_added_message_is_a_note_and_the_others_keep_their_source() -> Outcome {
    use ReplaySource::{New, Note, Saved};
    let sources = |messages: Vec<ReplayMessage>| {
        let sources = messages.into_iter().map(|message| message.source);
        sources.collect::<Vec<_>>()
    };
    let (noted, count) = note_unanswered_calls(chat()?);
    assert_eq!(sources(noted), [Saved, Saved, Note, New, New]);
    assert_eq!(count, 1);
    assert_eq!(
        sources(answer_unanswered_last_calls(chat()?)),
        [Saved, Saved, New, New, Note, Note]
    );
    assert_eq!(
        sources(strip_interrupted_tool_rounds(chat()?)),
        [Saved, Saved, New, New]
    );
    Ok(())
}
