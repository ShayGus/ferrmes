//! The rows of a tool round in `state.db`, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The cases are in `hermes/saved_chats.json`. They are the ones of `test_turn_budget_durable_rows.py`,
//! `test_close_interrupted_tool_sequence.py`, the durable part of `test_multimodal_tool_result_spill.py` and some more.
//! `test-kit/tools_rounds_oracle.py` saved each chat with the real store of Hermes.

use std::{
    collections::BTreeMap,
    error::Error,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_storage::{MessageSearch, Store, StoreError, StoreOptions, ToolRowChange};
use ferrmes_tools::{
    calls::IncomingToolCall,
    persistence::{
        ChatLog, close_interrupted_tool_sequence_json, closing_row, tool_calls_row, tool_result_row,
    },
    traits::ToolOutput,
};
use ferrmes_types::{
    AssistantMessage, CallUids, Content, Effect, Json, Message, MessageDetails, NewMessage,
    NewSession, OtherMessage, Role, SessionId, Source, StoredMessage, UserMessage,
};
use pretty_assertions::assert_eq;
use serde_json::{Map, Value, json};
use tempfile::TempDir;
use tokio::runtime::Builder;

mod hermes;

use hermes::{Outcome, list, matches_hermes, text};

const SAVED_CHATS: &str = include_str!("hermes/saved_chats.json");

type Shared<T> = Result<T, Box<dyn Error>>;

/// A chat in a file of its own.
struct Chat {
    _home: TempDir,
    store: Arc<Mutex<Store>>,
    session: SessionId,
    log: ChatLog,
}

impl Chat {
    fn new() -> Shared<Self> {
        let home = tempfile::tempdir()?;
        let mut store = Store::open(&home.path().join("state.db"), StoreOptions::default())?;
        let session = SessionId::new("chat")?;
        store.create_session(&NewSession::new(session.clone(), Source::new("cli")?))?;
        let store = Arc::new(Mutex::new(store));
        Ok(Self {
            _home: home,
            log: ChatLog::new(Arc::clone(&store), session.clone()),
            store,
            session,
        })
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn rows(&self) -> Shared<Vec<Value>> {
        let messages = self.store().messages(&self.session)?;
        let mut calls = BTreeMap::new();
        for message in &messages {
            for (call_id, uids) in &message.links.tool_calls {
                let CallUids::One(uid) = uids else {
                    return Err("two calls with one id in one answer".into());
                };
                calls.insert(
                    uid.as_wtf8().to_string_lossy().into_owned(),
                    json!([id(message)?, call_id.as_wtf8().to_string_lossy()]),
                );
            }
        }
        messages
            .iter()
            .map(|message| saved_row(message, &calls))
            .collect()
    }

    fn texts(&self) -> Shared<Vec<Value>> {
        let rows = self.rows()?;
        Ok(rows.into_iter().map(|row| row["content"].clone()).collect())
    }

    /// The numbers of the found rows: only current ones, or also those in the archive.
    fn found(&self, word: &str, with_inactive: bool) -> Shared<Vec<i64>> {
        let search = MessageSearch {
            with_inactive,
            ..MessageSearch::new(word)
        };
        let hits = self.store().search_messages(&search)?;
        let mut ids: Vec<_> = hits
            .iter()
            .filter_map(|hit| hit.id)
            .map(ferrmes_types::MessageId::get)
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }
}

fn id(message: &StoredMessage) -> Shared<i64> {
    Ok(message.id.sqlite_id().ok_or("no number of a row")?.get())
}

/// `saved_row` of the oracle: each column that has a value.
fn saved_row(message: &StoredMessage, calls: &BTreeMap<String, Value>) -> Shared<Value> {
    let mut row = Map::new();
    let mut add = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            row.insert(name.to_owned(), value);
        }
    };
    let text = |content: &Content| match content {
        Content::Empty => Ok(None),
        Content::Text(text) => Ok(Some(json!(text))),
        other => Err(format!("no text: {other:?}")),
    };
    add("id", Some(id(message)?.into()));
    let mut tool_calls = Vec::new();
    match &message.body {
        Message::User(user) => {
            add("role", Some("user".into()));
            add("content", text(&user.content)?);
        }
        Message::Assistant(answer) => {
            add("role", Some("assistant".into()));
            add("content", text(&answer.content)?);
            add(
                "finish_reason",
                answer.finish_reason.clone().map(Value::from),
            );
            tool_calls = answer
                .tool_calls
                .iter()
                .map(|call| serde_json::from_str(call.as_json().as_str()))
                .collect::<Result<Vec<Value>, _>>()?;
        }
        Message::Tool(result) => {
            add("role", Some("tool".into()));
            add("content", text(&result.content)?);
            add(
                "tool_call_id",
                result
                    .call_id
                    .as_ref()
                    .map(|id| id.as_wtf8().to_string_lossy().into()),
            );
            add("tool_name", result.tool_name.clone().map(Value::from));
            add(
                "effect_disposition",
                result.effect.as_ref().map(|effect| effect.as_str().into()),
            );
        }
        other => return Err(format!("another role: {other:?}").into()),
    }
    let details = &message.details;
    add("api_content", details.api_content.clone().map(Value::from));
    add(
        "display_kind",
        details.display_kind.clone().map(Value::from),
    );
    add(
        "tool_calls",
        (!tool_calls.is_empty()).then(|| tool_calls.into()),
    );
    let metadata = metadata(details)?;
    add("display_metadata", metadata);
    if let Some(uid) = &message.links.answered_call {
        let call = calls.get(uid.as_wtf8().to_string_lossy().as_ref());
        add(
            "answers",
            Some(call.ok_or("a result names a call that no row has")?.clone()),
        );
    }
    Ok(row.into())
}

fn metadata(details: &MessageDetails) -> Shared<Option<Value>> {
    let metadata = serde_json::from_str(Json::from(&details.display_metadata).as_str())?;
    Ok((!details.display_metadata.is_empty()).then_some(metadata))
}

fn output(content: &Value) -> ToolOutput {
    match content {
        Value::Array(parts) => ToolOutput::Multimodal {
            content: parts.clone(),
            text_summary: "not for the file".to_owned(),
        },
        content => ToolOutput::Text(content.as_str().unwrap_or_default().to_owned()),
    }
}

fn new_message(row: &Value) -> Shared<NewMessage> {
    let owned = |key: &str| row[key].as_str().map(str::to_owned);
    let content = Content::from(row["content"].clone());
    let mut message = match text(row, "role")? {
        "user" => UserMessage::new(content).into(),
        "assistant" => {
            let calls: Vec<IncomingToolCall> =
                serde_json::from_value(row.get("calls").cloned().unwrap_or(json!([])))?;
            let answer = AssistantMessage {
                content,
                finish_reason: owned("finish_reason"),
                ..AssistantMessage::default()
            };
            tool_calls_row(answer, &calls)
        }
        "tool" => {
            let effect = owned("effect").map(Effect::from);
            tool_result_row(
                text(row, "id")?,
                text(row, "name")?,
                &output(&row["content"]),
                effect,
            )
        }
        role => return Err(format!("no role {role}").into()),
    };
    message.details = MessageDetails {
        api_content: owned("api_content"),
        ..MessageDetails::default()
    };
    Ok(message)
}

async fn saved_chat(case: &Value) -> Shared<Value> {
    let mut chat = Chat::new()?;
    for step in list(case, "steps") {
        if let Some(close) = step.get("close") {
            let row = closing_row(
                close["final_response"].as_str(),
                close["stopped"] == json!(true),
            );
            chat.log.append(vec![row]).await?;
        } else if let Some(change) = step["change"].as_object() {
            let outputs: Vec<_> = change
                .iter()
                .map(|(id, content)| (id.as_str(), output(content)))
                .collect();
            let changes: Vec<_> = outputs.iter().map(|(id, output)| (*id, output)).collect();
            assert!(chat.log.change_results(&changes).await);
        } else {
            let rows = list(step, "save").iter().map(new_message);
            chat.log.append(rows.collect::<Shared<_>>()?).await?;
        }
    }
    let shown = chat
        .store()
        .reader()?
        .shown_messages(&chat.session)?
        .ok_or("no chat")?;
    let shown = shown
        .iter()
        .map(|shown| id(&shown.message))
        .collect::<Shared<Vec<_>>>()?;
    let words = list(case, "words").iter().filter_map(Value::as_str);
    let found = words.map(|word| Ok([chat.found(word, false)?, chat.found(word, true)?]));
    let found = found.collect::<Shared<Vec<_>>>()?;
    Ok(json!({"rows": chat.rows()?, "shown": shown, "found": found}))
}

/// Each step of a case is a write of its own, so a result must find the call of an earlier write.
fn is_saved_as_in_hermes(list: &str) -> Outcome {
    let runtime = Builder::new_current_thread().build()?;
    matches_hermes(SAVED_CHATS, list, |case| runtime.block_on(saved_chat(case)))
}

/// `_assistant_tool_call_dict`, and the links that `tool_call_uid_from_history` and `append_messages_batch` make.
#[test]
fn a_result_has_the_link_to_its_call() -> Outcome {
    is_saved_as_in_hermes("answered_calls")
}

/// `_db_flush_row` and `_durable_content`: marks in place of pictures, `""` or no content, and the text for the model.
#[test]
fn a_row_has_the_text_that_hermes_saves() -> Outcome {
    is_saved_as_in_hermes("saved_texts")
}

/// `sync_rewritten_tool_rows`: the row keeps its number and its place, and only the archive has the full text.
#[test]
fn a_result_that_becomes_shorter_changes_at_its_place() -> Outcome {
    is_saved_as_in_hermes("changed_results")
}

/// `close_interrupted_tool_sequence`, for the messages of a request and for the row in the file.
#[test]
fn a_stopped_round_gets_one_closing_answer() -> Outcome {
    matches_hermes(SAVED_CHATS, "close_interrupted_tool_sequence", |case| {
        let messages = list(case, "roles").iter().map(|role| {
            let message = json!({"role": role, "content": "text"});
            message.as_object().cloned().unwrap_or_default()
        });
        let mut messages: Vec<_> = messages.collect();
        let (count, answer) = (messages.len(), case["final_response"].as_str());
        let stopped = case["stopped"] == json!(true);
        let closed = close_interrupted_tool_sequence_json(&mut messages, answer, stopped);
        let mut added = messages.split_off(count);
        for row in &mut added {
            let time = row.shift_remove("timestamp").and_then(|time| time.as_f64());
            assert!(time.is_some_and(|time| time > 0.0));
            let saved = closing_row(answer, stopped);
            assert!(saved.timestamp.is_some());
            assert_eq!(closing_json(&saved)?, Value::Object(row.clone()));
        }
        Ok(json!({"closed": closed, "added": added}))
    })
}

fn closing_json(row: &NewMessage) -> Shared<Value> {
    let Message::Assistant(answer) = &row.body else {
        return Err("another role".into());
    };
    let Content::Text(content) = &answer.content else {
        return Err("no text".into());
    };
    let mut message = json!({"role": "assistant", "content": content});
    let metadata = metadata(&row.details)?;
    let values = [
        (
            "display_kind",
            row.details.display_kind.clone().map(Value::from),
        ),
        (
            "api_content",
            row.details.api_content.clone().map(Value::from),
        ),
        (
            "finish_reason",
            answer.finish_reason.clone().map(Value::from),
        ),
        ("display_metadata", metadata),
    ];
    for (name, value) in values {
        if let Some(value) = value {
            message[name] = value;
        }
    }
    Ok(message)
}

/// Two calls with a saved result each.
async fn two_results(chat: &mut Chat) -> Shared<Vec<ferrmes_storage::Appended>> {
    let calls = ["call_1", "call_2"].map(|id| IncomingToolCall::new(id, "terminal", "{}"));
    let answer = tool_calls_row(AssistantMessage::default(), &calls);
    let result =
        |id, text: &str| tool_result_row(id, "terminal", &ToolOutput::Text(text.to_owned()), None);
    let rows = vec![
        answer,
        result("call_1", "first output"),
        result("call_2", "second output"),
    ];
    Ok(chat.log.append(rows).await?)
}

/// `test_rewrite_pruned_rows_refuses_before_any_write`: another writer owns the second row, so the first one stays too.
#[tokio::test]
async fn a_row_that_another_program_changed_refuses_the_whole_change() -> Outcome {
    let mut chat = Chat::new()?;
    let saved = two_results(&mut chat).await?;
    let of_other_program = ToolRowChange {
        id: saved[2].id,
        snapshot: saved[2].snapshot.clone().ok_or("no snapshot")?,
        content: "from another program".into(),
    };
    chat.store()
        .change_tool_rows(&chat.session, &[of_other_program])?;
    let stub = ToolOutput::Text("stub".to_owned());
    assert!(
        !chat
            .log
            .change_results(&[("call_1", &stub), ("call_2", &stub)])
            .await
    );
    assert_eq!(
        chat.texts()?,
        [
            Value::Null,
            "first output".into(),
            "from another program".into()
        ]
    );
    // The log still knows the row that did not move.
    assert!(chat.log.change_results(&[("call_1", &stub)]).await);
    assert_eq!(
        chat.texts()?,
        [Value::Null, "stub".into(), "from another program".into()]
    );
    Ok(())
}

/// `sync_rewritten_tool_rows` passes over a result that never got a row, and changes the others.
#[tokio::test]
async fn a_result_without_a_row_does_not_stop_the_other_changes() -> Outcome {
    let mut chat = Chat::new()?;
    two_results(&mut chat).await?;
    let stub = ToolOutput::Text("stub".to_owned());
    assert!(
        !chat
            .log
            .change_results(&[("call_9", &stub), ("call_2|fc_2", &stub)])
            .await
    );
    assert_eq!(
        chat.texts()?,
        [Value::Null, "first output".into(), "stub".into()]
    );
    Ok(())
}

/// The refused write had a call with the id of an earlier one. The result must not name a call that is not in the file.
#[tokio::test]
async fn a_failed_write_leaves_no_call_that_a_result_can_answer() -> Outcome {
    let mut chat = Chat::new()?;
    let calls = [IncomingToolCall::new("call_1", "terminal", "{}")];
    let answer = || tool_calls_row(AssistantMessage::default(), &calls);
    chat.log.append(vec![answer()]).await?;
    let without_role = OtherMessage::new(Role::from(""), "text");
    let refused = chat.log.append(vec![answer(), without_role.into()]).await;
    assert!(matches!(refused, Err(StoreError::NoRole)));
    chat.log
        .append_result(
            "call_1",
            "terminal",
            &ToolOutput::Text("ok".to_owned()),
            None,
        )
        .await?;
    let rows = chat.rows()?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["answers"], json!([1, "call_1"]));
    Ok(())
}

/// `_persist_disabled`: a chat that nobody saves is no error, and nothing says that a text is in the file.
#[tokio::test]
async fn an_unsaved_chat_takes_each_row_and_keeps_none() -> Outcome {
    let mut log = ChatLog::unsaved();
    let output = ToolOutput::Text("ok".to_owned());
    let rows = vec![tool_result_row("call_1", "terminal", &output, None)];
    assert_eq!(log.append(rows).await?, []);
    assert!(log.change_results(&[("call_1", &output)]).await);
    Ok(())
}
