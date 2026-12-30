//! Saves the rows of a tool round in `state.db`: first the calls, then each result as soon as it is there. A stop of
//! the program between two rows loses no result. [`crate::replay`] tells the model about the calls without one.
//!
//! Ported from Hermes Agent v1.0.8 `agent/session_persistence.py`, `session_rules/turns.py` and
//! `agent/message_sanitization.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashMap,
    fmt, mem,
    panic::resume_unwind,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_storage::{Appended, OpenCalls, Store, StoreError, ToolRowChange, has_notes};
use ferrmes_types::{
    AssistantMessage, BatchMessage, Content, Effect, Json, JsonObject, Message, MessageDetails,
    NewMessage, SessionId, Timestamp, ToolCall, ToolCallId, ToolMessage,
};
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{info, warn};

use crate::{
    calls::IncomingToolCall,
    json_fmt::{python_str, strip},
    results::is_truthy_value,
    traits::{BoxFuture, ToolOutput},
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

/// A change of `state.db`.
pub type ChatChange = Box<dyn FnOnce(&mut Store) -> Result<(), StoreError> + Send>;

/// Makes the changes of a chat in `state.db`, one after the other. The work does not block the caller.
pub trait ChatWriter: Send + Sync {
    fn write(self: Arc<Self>, change: ChatChange) -> BoxFuture<'static, Result<(), StoreError>>;
}

impl ChatWriter for Mutex<Store> {
    fn write(self: Arc<Self>, change: ChatChange) -> BoxFuture<'static, Result<(), StoreError>> {
        Box::pin(async move {
            let written = spawn_blocking(move || {
                let mut store = self.lock().unwrap_or_else(PoisonError::into_inner);
                change(&mut store)
            });
            match written.await {
                Ok(result) => result,
                Err(error) => match error.try_into_panic() {
                    Ok(panic) => resume_unwind(panic),
                    Err(error) => Err(StoreError::NotWritable(error.to_string())),
                },
            }
        })
    }
}

/// A row that a turn added to the chat.
#[derive(Clone, Debug, PartialEq)]
pub struct LoggedRow {
    pub row: BatchMessage,
    /// What the store gave to the row. `None` if `state.db` does not have it.
    pub saved: Option<Appended>,
    /// A result that no tool wrote, because the call was wrong. In Hermes, the later requests of the same turn name the
    /// call before the text of such a result, and all other requests name it after the text.
    pub is_of_wrong_call: bool,
}

/// Saves the rows of one turn at the end of a chat.
///
/// It remembers the calls and rows of the turn, so that each result gets the link to its call, and a result that
/// becomes shorter later changes at its place.
#[derive(Default)]
pub struct ChatLog {
    /// `None` for a chat that nobody saves.
    chat: Option<(Arc<dyn ChatWriter>, SessionId)>,
    open_calls: OpenCalls,
    rows: Vec<LoggedRow>,
    /// The place of each result in `rows`, by the id of its call.
    results: HashMap<String, usize>,
}

impl fmt::Debug for ChatLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatLog")
            .field("rows", &self.rows)
            .finish_non_exhaustive()
    }
}

impl ChatLog {
    #[must_use]
    pub fn new(writer: Arc<dyn ChatWriter>, session: SessionId) -> Self {
        Self {
            chat: Some((writer, session)),
            ..Self::default()
        }
    }

    /// For a chat that nobody saves.
    #[must_use]
    pub fn unsaved() -> Self {
        Self::default()
    }

    /// The rows since the last call, also those that `state.db` did not take. Results before them do not change any
    /// more.
    pub fn take_rows(&mut self) -> Vec<LoggedRow> {
        self.results.clear();
        mem::take(&mut self.rows)
    }

    /// Saves the rows of an answer with calls: all of them, or none. Results among them are of calls that were wrong. An
    /// unsaved chat gives an empty list.
    ///
    /// # Errors
    ///
    /// See [`Store::append_batch`]. After an error, no tool may start: a later program would not know about it.
    pub async fn append(&mut self, rows: Vec<NewMessage>) -> Result<Vec<Appended>, StoreError> {
        self.add(rows, true).await
    }

    async fn add(
        &mut self,
        rows: Vec<NewMessage>,
        is_of_check: bool,
    ) -> Result<Vec<Appended>, StoreError> {
        let mut rows: Vec<_> = rows.into_iter().map(BatchMessage::from).collect();
        let mut open_calls = self.open_calls.clone();
        for row in &mut rows {
            keep_sent_text(&mut row.message);
            open_calls.link(row);
        }
        let of_store = rows.clone();
        let saved = self
            .write(move |store, session| store.append_batch(session, &of_store))
            .await;
        // A result must not get the link to a call that no later program can find.
        if saved.is_ok() {
            self.open_calls = open_calls;
        }
        let mut of_rows = saved.as_ref().ok().into_iter().flatten().flatten().cloned();
        for row in rows {
            let id = result_id(&row);
            let is_of_wrong_call = is_of_check && id.is_some();
            if let Some(id) = id {
                self.results.insert(id, self.rows.len());
            }
            self.rows.push(LoggedRow {
                is_of_wrong_call,
                row,
                saved: of_rows.next(),
            });
        }
        saved.map(Option::unwrap_or_default)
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
        self.add(vec![row], false).await.map(|_| ())
    }

    /// Puts the last results into the order of these calls. Calls that run beside each other save their results in the
    /// order in which they end, and `state.db` keeps that order. The model reads the order of the calls.
    pub(crate) fn order_last_results(&mut self, call_ids: &[&str]) {
        let ids = call_ids.iter().map(|id| normalize_tool_call_id(id));
        let places: HashMap<_, _> = ids.enumerate().map(|(place, id)| (id, place)).collect();
        let place_of = |row: &LoggedRow| places.get(&*result_id(&row.row)?).copied();
        let before = self.rows.iter().rposition(|row| place_of(row).is_none());
        let first = before.map_or(0, |before| before + 1);
        self.rows[first..].sort_by_key(place_of);
        for (place, row) in self.rows.iter().enumerate().skip(first) {
            if let Some(id) = result_id(&row.row) {
                self.results.insert(id, place);
            }
        }
    }

    /// Changes the content of saved results at their place (`sync_rewritten_tool_rows`). The full text stays in the
    /// archive of the chat, where a search finds it.
    ///
    /// False means that a saved row keeps its old text. That is no error of the turn.
    pub async fn change_results(&mut self, changes: &[(&str, &ToolOutput)]) -> bool {
        let mut has_all_rows = true;
        let (mut places, mut of_store) = (Vec::new(), Vec::new());
        for (id, output) in changes {
            let place = self.results.get(normalize_tool_call_id(id)).copied();
            let Some((place, row)) =
                place.and_then(|place| Some((place, self.rows.get_mut(place)?)))
            else {
                has_all_rows = false;
                continue;
            };
            let content = saved_content(output);
            if let Message::Tool(result) = &mut row.row.message.body {
                result.content = content.clone();
            }
            let saved = row.saved.as_ref();
            let Some((id, snapshot)) =
                saved.and_then(|saved| Some((saved.id, saved.snapshot.clone()?)))
            else {
                has_all_rows = false;
                continue;
            };
            places.push(place);
            of_store.push(ToolRowChange {
                id,
                snapshot,
                content,
            });
        }
        if self.chat.is_none() {
            return true;
        }
        if of_store.is_empty() {
            return has_all_rows;
        }
        let answer = self
            .write(move |store, session| store.change_tool_rows(session, &of_store))
            .await;
        match answer {
            Ok(snapshots) => {
                for (place, snapshot) in places.into_iter().zip(snapshots.unwrap_or_default()) {
                    if let Some(saved) = &mut self.rows[place].saved {
                        saved.snapshot = Some(snapshot);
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
                warn!(target: "run_agent", "Tool-result rewrite not persisted: {}", error.log_message());
                false
            }
        }
    }

    async fn write<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut Store, &SessionId) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<Option<T>, StoreError> {
        let Some((writer, session)) = self.chat.clone() else {
            return Ok(None);
        };
        let answer = Arc::new(Mutex::new(None));
        let of_change = Arc::clone(&answer);
        let work = move |store: &mut Store| {
            let result = change(store, &session)?;
            *of_change.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            Ok(())
        };
        writer.write(Box::new(work)).await?;
        let answer = answer.lock().unwrap_or_else(PoisonError::into_inner).take();
        Ok(answer)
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
