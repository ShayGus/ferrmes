//! Saves the rows of a tool round in `state.db`: first the calls, then each result as soon as it is there. A stop of
//! the program between two rows loses no result. [`crate::replay`] tells the model about the calls without one.
//!
//! Ported from Hermes Agent v1.0.8 `agent/session_persistence.py`, `session_rules/turns.py` and
//! `agent/message_sanitization.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    panic::resume_unwind,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_storage::{Appended, OpenCalls, Store, StoreError, ToolRowChange, has_notes};
use ferrmes_types::{
    AssistantMessage, BatchMessage, Content, Effect, Json, JsonObject, Message, MessageDetails,
    MessageId, NewMessage, SessionId, Timestamp, ToolCall, ToolCallId, ToolMessage,
};
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{info, warn};

use crate::{
    calls::IncomingToolCall,
    json_fmt::{python_str, strip},
    results::is_truthy_value,
    traits::ToolOutput,
};

/// What the model reads when a stop left a round without an answer (`_INTERRUPTED_PLACEHOLDER`).
pub const INTERRUPTED_PLACEHOLDER: &str = "[interrupt: no assistant output for this turn]";

/// The row of an answer with tool calls. `answer` has everything but the calls. Its text is the one for the chat:
/// without blocks of thinking, and with hidden keys.
#[must_use]
pub fn tool_calls_row(answer: AssistantMessage, tool_calls: &[IncomingToolCall]) -> NewMessage {
    let calls = tool_calls.iter().enumerate();
    AssistantMessage {
        tool_calls: calls
            .map(|(index, call)| ToolCall::from(call.to_stored_json(index)))
            .collect(),
        ..answer
    }
    .into()
}

/// The row of a tool result. A saved chat holds texts only: a picture leaves a mark at its place.
#[must_use]
pub fn tool_result_row(
    tool_call_id: &str,
    tool_name: &str,
    output: &ToolOutput,
    effect: Option<Effect>,
) -> NewMessage {
    ToolMessage {
        content: saved_content(output),
        call_id: Some(ToolCallId::from(normalize_tool_call_id(tool_call_id))),
        tool_name: Some(tool_name.to_owned()),
        effect,
    }
    .into()
}

/// The call id of `call_id|response_item_id`. An id without a `|` stays as it is (`_normalize_tool_call_id`).
pub(crate) fn normalize_tool_call_id(id: &str) -> &str {
    id.split_once('|').map_or(id, |(call_id, _)| strip(call_id))
}

/// `_durable_content` for the list of parts that a tool message has in a running chat.
fn saved_content(output: &ToolOutput) -> Content {
    let parts = match output {
        ToolOutput::Text(text) => return Content::Text(text.clone()),
        ToolOutput::Multimodal { content, .. } => content,
    };
    let texts: Vec<String> = parts.iter().filter_map(part_text).collect();
    if texts.is_empty() {
        return Content::Empty;
    }
    Content::Text(texts.join("\n"))
}

fn part_text(part: &Value) -> Option<String> {
    let part = part.as_object()?;
    Some(match part.get("type")?.as_str()? {
        "text" => part.get("text").map_or_default(python_str),
        "image" | "image_url" | "input_image" => image_mark(part),
        "audio" | "input_audio" => "[audio omitted: not kept in saved history]".to_owned(),
        _ => return None,
    })
}

/// The size that the tool chose stays in the mark, so a later turn can send the picture again as it was.
fn image_mark(part: &Map<String, Value>) -> String {
    let of_url = || part.get("image_url")?.as_object()?.get("detail");
    let detail = part.get("detail").filter(|detail| is_truthy_value(detail));
    match detail.or_else(of_url).and_then(Value::as_str) {
        Some(detail @ ("low" | "high" | "auto")) => format!("[screenshot detail={detail}]"),
        _ => "[screenshot]".to_owned(),
    }
}

/// The answer that closes a round after a stop or an error. Without it, the next message of the user would follow a
/// tool result, and some models then invent the missing answer.
///
/// Without a text for the user the row is hidden, and only the model reads [`INTERRUPTED_PLACEHOLDER`]. `stopped` marks
/// a stop by the user or by another interrupt.
#[must_use]
pub fn closing_row(final_response: Option<&str>, stopped: bool) -> NewMessage {
    let text = final_response.map_or("", strip);
    let is_hidden = text.is_empty() || text == INTERRUPTED_PLACEHOLDER;
    let mut details = MessageDetails::default();
    if is_hidden {
        details.display_kind = Some("hidden".to_owned());
        details.api_content = Some(INTERRUPTED_PLACEHOLDER.to_owned());
    }
    if stopped {
        let mut metadata = JsonObject::default();
        metadata.insert("interrupted", Json::from(true));
        details.display_metadata = metadata;
    }
    let answer = AssistantMessage {
        content: Content::Text(if is_hidden { "" } else { text }.to_owned()),
        finish_reason: stopped.then(|| "interrupted".to_owned()),
        ..AssistantMessage::default()
    };
    NewMessage {
        details,
        timestamp: Some(Timestamp::now()),
        ..NewMessage::from(answer)
    }
}

/// Adds the [`closing_row`] to messages in the JSON form of a request, if the last one is a tool result. Says whether
/// it did (`close_interrupted_tool_sequence`).
pub fn close_interrupted_tool_sequence_json(
    messages: &mut Vec<Map<String, Value>>,
    final_response: Option<&str>,
    stopped: bool,
) -> bool {
    let last_role = messages.last().and_then(|last| last.get("role"));
    if last_role.and_then(Value::as_str) != Some("tool") {
        return false;
    }
    let text = final_response.map_or("", strip);
    let mut row = if text.is_empty() || text == INTERRUPTED_PLACEHOLDER {
        json!({"role": "assistant", "content": "", "display_kind": "hidden", "api_content": INTERRUPTED_PLACEHOLDER})
    } else {
        json!({"role": "assistant", "content": text})
    };
    if stopped {
        row["finish_reason"] = "interrupted".into();
        row["display_metadata"] = json!({"interrupted": true});
    }
    row["timestamp"] = Timestamp::now().as_secs_f64().into();
    let Value::Object(row) = row else {
        return false;
    };
    messages.push(row);
    true
}

/// Saves the rows of one turn at the end of a chat.
///
/// It remembers the calls and rows of the turn, so that each result gets the link to its call, and a result that
/// becomes shorter later changes at its place.
#[derive(Debug, Default)]
pub struct ChatLog {
    /// `None` for a chat that nobody saves.
    chat: Option<(Arc<Mutex<Store>>, SessionId)>,
    open_calls: OpenCalls,
    results: HashMap<String, SavedResult>,
}

#[derive(Clone, Debug)]
struct SavedResult {
    id: MessageId,
    snapshot: String,
}

impl ChatLog {
    #[must_use]
    pub fn new(store: Arc<Mutex<Store>>, session: SessionId) -> Self {
        Self {
            chat: Some((store, session)),
            ..Self::default()
        }
    }

    /// For a chat that nobody saves.
    #[must_use]
    pub fn unsaved() -> Self {
        Self::default()
    }

    /// Saves these rows: all of them, or none. An unsaved chat gives an empty list.
    ///
    /// # Errors
    ///
    /// See [`Store::append_batch`]. After an error, no tool may start: a later program would not know about it.
    pub async fn append(&mut self, rows: Vec<NewMessage>) -> Result<Vec<Appended>, StoreError> {
        let mut rows: Vec<_> = rows.into_iter().map(BatchMessage::from).collect();
        let mut open_calls = self.open_calls.clone();
        for row in &mut rows {
            keep_sent_text(&mut row.message);
            open_calls.link(row);
        }
        let ids: Vec<_> = rows.iter().map(result_id).collect();
        let saved = self
            .write(move |store, session| store.append_batch(session, &rows))
            .await?
            .unwrap_or_default();
        self.open_calls = open_calls;
        for (id, row) in ids.into_iter().zip(&saved) {
            if let (Some(id), Some(snapshot)) = (id, row.snapshot.clone()) {
                self.results.insert(
                    id,
                    SavedResult {
                        id: row.id,
                        snapshot,
                    },
                );
            }
        }
        Ok(saved)
    }

    /// Saves one tool result.
    ///
    /// # Errors
    ///
    /// See [`append`](Self::append).
    pub async fn append_result(
        &mut self,
        tool_call_id: &str,
        tool_name: &str,
        output: &ToolOutput,
        effect: Option<Effect>,
    ) -> Result<(), StoreError> {
        let row = tool_result_row(tool_call_id, tool_name, output, effect);
        self.append(vec![row]).await.map(|_| ())
    }

    /// Changes the content of saved results at their place (`sync_rewritten_tool_rows`). The full text stays in the
    /// archive of the chat, where a search finds it.
    ///
    /// False means that a saved row keeps its old text. That is no error of the turn.
    pub async fn change_results(&mut self, changes: &[(&str, &ToolOutput)]) -> bool {
        if self.chat.is_none() {
            return true;
        }
        let wanted = changes.len();
        let (ids, changes): (Vec<_>, Vec<_>) = changes
            .iter()
            .filter_map(|(id, output)| {
                let id = normalize_tool_call_id(id);
                let saved = self.results.get(id)?;
                let change = ToolRowChange {
                    id: saved.id,
                    snapshot: saved.snapshot.clone(),
                    content: saved_content(output),
                };
                Some((id, change))
            })
            .unzip();
        let has_all_rows = changes.len() == wanted;
        if changes.is_empty() {
            return has_all_rows;
        }
        let answer = self
            .write(move |store, session| store.change_tool_rows(session, &changes))
            .await;
        match answer {
            Ok(snapshots) => {
                for (id, snapshot) in ids.iter().zip(snapshots.unwrap_or_default()) {
                    if let Some(saved) = self.results.get_mut(*id) {
                        saved.snapshot = snapshot;
                    }
                }
                has_all_rows
            }
            Err(error @ StoreError::RowMoved(_)) => {
                info!(target: "run_agent",
                    "Tool-result rewrite not persisted; the stored row keeps the full body: {error}"
                );
                false
            }
            Err(error) => {
                warn!(target: "run_agent", "Tool-result rewrite not persisted: {error}");
                false
            }
        }
    }

    async fn write<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut Store, &SessionId) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<Option<T>, StoreError> {
        let Some((store, session)) = self.chat.clone() else {
            return Ok(None);
        };
        let written = spawn_blocking(move || {
            let mut store = store.lock().unwrap_or_else(PoisonError::into_inner);
            change(&mut store, &session)
        });
        match written.await {
            Ok(result) => result.map(Some),
            Err(error) => match error.try_into_panic() {
                Ok(panic) => resume_unwind(panic),
                Err(error) => Err(StoreError::NotWritable(error.to_string())),
            },
        }
    }
}

/// A reader takes the notes of the memory out of a text. The next request must have the text as the model got it.
fn keep_sent_text(message: &mut NewMessage) {
    let content = match &message.body {
        Message::User(user) => &user.content,
        Message::Assistant(answer) => &answer.content,
        _ => return,
    };
    let Content::Text(text) = content else {
        return;
    };
    let sent = &mut message.details.api_content;
    if sent.as_ref() == Some(text) {
        *sent = None;
    }
    if sent.is_none() && has_notes(text) {
        *sent = Some(text.clone());
    }
}

fn result_id(row: &BatchMessage) -> Option<String> {
    let Message::Tool(result) = &row.message.body else {
        return None;
    };
    let id = result.call_id.as_ref()?.as_wtf8();
    Some(id.to_string_lossy().into_owned())
}
