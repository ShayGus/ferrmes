//! What the database gets of a turn: first the question, then the answer and the result.

use std::sync::Arc;

use rusqlite::Transaction;
use serde_json::{Value, json};

use super::{
    ids::{Epoch, RowId},
    llm::{Message, Role},
    rpc::Refusal,
    session::About,
    store::{
        StoreError, chats,
        queue::{self, Admission},
        transcript::{self, NewRow, SavedRow},
    },
    text::WireText,
    turn::{Added, Keep, TurnEnd},
    usage::ChatUsage,
    wire::Outcome,
};

/// Tells a client that the model refused the question.
const REFUSED: &str = "content_refused";
/// The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const REFUSAL_NOTICE: &str =
    "This message was refused by the model's safety filter — try a different query.";

/// The start of a turn.
pub(super) struct Started {
    pub(super) message: Admission,
    /// What the model gets. The last message is the question.
    pub(super) chat: Vec<Message>,
    /// The number of messages before the question.
    pub(super) before: u32,
    /// The question in the file. The file does not have it when the operator wants no new turns.
    pub(super) question: Option<SavedRow>,
}

/// Starts the turn of the oldest message that waits, if there is one. `now` is in seconds from 1970.
pub(super) fn start(
    change: &Transaction<'_>,
    epoch: Epoch,
    about: &About,
    runs_dry: bool,
    now: f64,
) -> Result<Option<Started>, Refusal> {
    let Some(message) = queue::claim(change, epoch, &about.id)? else {
        return Ok(None);
    };
    chats::reopen(change, &about.transcript)?;
    let mut chat = transcript::for_the_model(change, &about.transcript)?;
    let before = transcript::count(change, &about.transcript)?;
    if runs_dry {
        return Ok(Some(Started {
            message,
            chat,
            before,
            question: None,
        }));
    }
    let written = message.input.text.readable();
    let for_the_model = message.input.text_for_model();
    let for_the_model = for_the_model.map(WireText::readable);
    let origin = transcript::origin(&about.id, &message.id, &message.request)?;
    let row = NewRow {
        content: written,
        text_for_model: for_the_model,
        admission: Some(&message.id),
        display_metadata: Some(&origin),
        timestamp: now,
        ..NewRow::default()
    };
    let question = transcript::add(change, &about.transcript, Role::User, &row)?;
    chat.push(Message::new(
        Role::User,
        for_the_model.unwrap_or(written).trim(),
    ));
    Ok(Some(Started {
        message,
        chat,
        before,
        question: Some(question),
    }))
}

/// The end of a turn.
pub(super) struct Ended {
    pub(super) about: Arc<About>,
    pub(super) message: Admission,
    pub(super) before: u32,
    pub(super) question: Option<SavedRow>,
    pub(super) end: TurnEnd,
    /// What the chat used, with this turn.
    pub(super) usage: ChatUsage,
    /// Seconds from 1970.
    pub(super) now: f64,
}

impl Ended {
    /// Writes the messages and the result of the turn. Returns the rows of its messages for the clients.
    pub(super) fn save(&self, change: &Transaction<'_>) -> Result<Option<Value>, StoreError> {
        let about = &*self.about;
        let (messages, rows) = self.save_messages(change)?;
        let used = self.end.usage;
        if let Ok(route) = &about.route {
            chats::add_usage(change, &about.transcript, route, used, self.now)?;
        }
        let stats = self.usage.stats(about.route.as_ref().ok());
        if self.question.is_some() {
            let folder = format!("{}/sessions", about.gateway.profile_id);
            chats::note_size(
                change,
                &folder,
                &about.id,
                stats.last_prompt_tokens,
                self.now,
            )?;
        }
        let result = match &self.question {
            Some(_) => self.result(&messages, rows.as_ref()),
            None => json!({
                "_messages_are_turn_suffix": true, "final_response": self.end.response, "messages": [],
            }),
        };
        let usage = match &self.question {
            Some(_) => json!({
                "input_tokens": used.tokens.prompt_tokens, "output_tokens": used.tokens.completion_tokens,
                "total_tokens": used.tokens.total(),
            }),
            None => json!({}),
        };
        queue::settle(
            change,
            &self.message,
            self.end.outcome.name(),
            json!({"result": result, "session_usage": stats, "usage": usage}),
        )?;
        Ok(rows)
    }

    /// Returns the messages after the question, and the numbers of the rows.
    fn save_messages(
        &self,
        change: &Transaction<'_>,
    ) -> Result<(Vec<Value>, Option<Value>), StoreError> {
        let chat = &self.about.transcript;
        let Some(question) = &self.question else {
            return Ok((Vec::new(), None));
        };
        if self.end.question == Keep::QuestionForThePerson {
            let mut metadata =
                transcript::origin(&self.about.id, &self.message.id, &self.message.request)?;
            metadata[REFUSED] = json!({"notice": REFUSAL_NOTICE});
            transcript::set_aside(change, chat, question.id, REFUSED, &metadata)?;
            return Ok((Vec::new(), None));
        }
        if !self.end.after_question.is_empty() {
            transcript::append(change, question.id, &self.end.after_question)?;
        }
        let mut messages = Vec::new();
        let mut rows = vec![question.id];
        let mut rows_of_user = vec![question.id];
        for added in &self.end.added {
            let row = NewRow {
                content: &added.message.content,
                finish_reason: added.finish_reason,
                display_kind: added.display_kind,
                display_metadata: added.display_metadata.as_ref(),
                timestamp: self.now,
                ..NewRow::default()
            };
            let saved = transcript::add(change, chat, added.message.role, &row)?;
            rows.push(saved.id);
            if added.message.role == Role::User {
                rows_of_user.push(saved.id);
            }
            messages.push(shown(added, &saved));
        }
        Ok((messages, Some(self.rows(question.id, &rows, &rows_of_user))))
    }

    fn rows(&self, question: RowId, rows: &[RowId], rows_of_user: &[RowId]) -> Value {
        let answer = match (&self.end.added[..], rows) {
            ([answer], [_, row]) if answer.finish_reason == Some("stop") => Some(row),
            _ => None,
        };
        let mut numbers = json!({
            "complete": answer.is_some(), "row_ids": rows, "user_row_id": question,
            "user_row_ids": rows_of_user,
        });
        if let Some(answer) = answer {
            numbers["final_assistant_row_id"] = json!(answer);
        }
        numbers
    }

    /// The result of the turn. The `hermes` command makes its output and its exit code from it.
    fn result(&self, messages: &[Value], rows: Option<&Value>) -> Value {
        let end = &self.end;
        let route = self.about.route.as_ref().ok();
        let stats = self.usage.snapshot(route);
        let tokens = &stats.tokens;
        let mut result = json!({
            "final_response": end.response, "completed": end.outcome == Outcome::Completed,
            "failed": end.outcome == Outcome::Failed, "interrupted": end.outcome == Outcome::Interrupted,
            "partial": end.is_partial, "error": end.error, "failure_reason": end.failure_reason,
            "turn_exit_reason": end.exit_reason, "messages": messages,
            // The list has only the messages after the question, and they are in the file.
            "history_offset": self.before, "_messages_are_turn_suffix": true, "agent_persisted": true,
            "session_id": self.about.transcript, "local_viewer": true,
            "model": route.map(|route| &route.model), "provider": route.map(|route| &route.provider),
            "api_calls": end.calls, "input_tokens": tokens.input_tokens,
            "output_tokens": tokens.output_tokens,
            "last_prompt_tokens": stats.last_prompt_tokens,
            "context_length": route.and_then(|route| route.context_length),
            // This port cannot do these things yet.
            "compacted_in_place": false, "compression_deferred": false, "compression_exhausted": false,
            "interrupt_message": null, "last_reasoning": null, "pending_steer": null,
            "response_previewed": false, "response_reused": false, "response_transformed": false,
            "silenced": false, "usage_limit": null,
        });
        if end.outcome != Outcome::Failed {
            for (name, value) in [
                ("cache_read_tokens", tokens.cache_read_tokens.into()),
                ("cache_write_tokens", tokens.cache_write_tokens.into()),
                ("reasoning_tokens", tokens.reasoning_tokens.into()),
                ("total_tokens", tokens.total_tokens.into()),
                ("estimated_cost_usd", 0.0.into()),
                ("cost_status", "unknown".into()),
                ("cost_source", "none".into()),
                ("pre_transform_response", Value::Null),
                ("service_tier", Value::Null),
            ] {
                result[name] = value;
            }
        }
        if end.failure_reason.is_some() {
            result["failure_retryable"] = end.can_retry.into();
        }
        if let Some(kind) = end.auth_kind {
            result["auth_kind"] = kind.into();
        }
        if let Some(rows) = rows {
            result["persisted_turn"] = rows.clone();
        }
        result
    }
}

/// A message of the turn as the result has it.
fn shown(added: &Added, saved: &SavedRow) -> Value {
    let mut message = json!({
        "role": added.message.role, "content": added.message.content, "_row_id": saved.id,
        "message_uid": saved.uid, "timestamp": saved.timestamp, "_db_persisted": true,
    });
    for (name, value) in [
        ("finish_reason", added.finish_reason.map(Value::from)),
        ("display_kind", added.display_kind.map(Value::from)),
        ("display_metadata", added.display_metadata.clone()),
        // This port does not keep the thoughts of a model.
        ("reasoning", added.is_one_answer.then_some(Value::Null)),
    ] {
        if let Some(value) = value {
            message[name] = value;
        }
    }
    message
}
