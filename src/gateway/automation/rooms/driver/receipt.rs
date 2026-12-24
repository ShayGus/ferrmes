//! The receipt of a turn that ended: its text, or why it failed. It is small enough for the log of the room.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::plan::publish::tools_of;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::fallible,
    python::{equal, str_of},
    rules::{
        HermesError, Rule,
        macros::plain,
        values::{Record, is_true},
    },
    turn::tools::or_nothing,
};

const CLASS: &str = "tui_gateway.hosted_room_driver:_TerminalReceipt";
pub(in crate::gateway::automation::rooms) const MOST_IN_TEXT: usize = 64 * 1024;
const MOST_IN_ERROR: usize = 4096;
const CUT: &str = "\n\n[Reply truncated. Ask the Bot to share the full result as a file.]";
/// The states of a turn that has an answer or an error.
pub(super) const ENDED: [&str; 2] = ["settled", "failed"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.hosted_room_driver:room_session_title",
        &[],
        |_call, room_id: Value| title(&room_id)
    ),
    plain!(
        "tui_gateway.hosted_room_driver:_member_id",
        &[],
        |_call, task: Value| member_of(&Dictionary::of(&task)?.value("payload"))
    ),
    fallible!(
        "tui_gateway.hosted_room_driver:_session_id",
        |_call, session: Dictionary| chat_id(&session)
    ),
    plain!(
        "tui_gateway.hosted_room_driver:_bounded_terminal_result",
        &[],
        |_call, receipt: Dictionary| short(&receipt)
    ),
];

/// How a turn ended.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(in crate::gateway::automation::rooms) struct End {
    pub(super) status: String,
    pub(super) settlement_id: Value,
    pub(super) result: Value,
}

impl End {
    /// The arguments for the step of the storage.
    pub(super) fn named(&self) -> Value {
        json!(self)
    }
}

pub(in crate::gateway::automation::rooms) type Receipt = Record<End>;

/// The answer to a stop: whether the member stopped, or the receipt of a turn that was ready before.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Outcome {
    IsStopped(bool),
    Ended(Receipt),
}

/// The name of the chat of a room, which nobody sees in a list.
pub(super) fn title(room: &Value) -> String {
    format!("Group: {}", str_of(room))
}

/// The member that the turn is for.
pub(in crate::gateway::automation::rooms) fn member_of(payload: &Value) -> String {
    let payload = Dictionary::of(payload).unwrap_or_default();
    let member = payload.some("target_member_id");
    or_nothing(
        &member
            .cloned()
            .unwrap_or_else(|| payload.value("target_profile")),
    )
}

/// The id of a chat that a member gave.
pub(super) fn chat_id(chat: &Dictionary) -> Done<String> {
    let id = chat.named("session_id").or_else(|| chat.named("id"));
    let id = id.and_then(Value::as_str).filter(|id| !id.is_empty());
    let wrong = || {
        HermesError::new(
            "builtins:ValueError",
            "session adapter returned no session_id",
        )
    };
    id.map(str::to_owned).ok_or_else(wrong)
}

/// The start of a long text, and whether something is missing.
/// `tui_gateway.hosted_room_driver:_truncate_utf8` of Hermes.
fn cut(text: &str, most: usize) -> (String, bool) {
    if text.len() <= most {
        return (text.to_owned(), false);
    }
    let end = text.floor_char_boundary(most.saturating_sub(CUT.len()));
    if end == 0 {
        return (CUT.trim().to_owned(), true);
    }
    (format!("{}{CUT}", &text[..end]), true)
}

/// The parts of a receipt that the log of the room keeps.
fn short(receipt: &Dictionary) -> Dictionary {
    let (text, is_cut) = cut(&or_nothing(&receipt.value("text")), MOST_IN_TEXT);
    let (error, is_error_cut) = cut(&or_nothing(&receipt.value("error")), MOST_IN_ERROR);
    let mut result = Dictionary::default();
    result.put("message_id", receipt.value("message_id"));
    result.put("text", text);
    if !error.is_empty() {
        result.put("error", error);
    }
    if is_cut || is_error_cut {
        result.put("truncated", true);
    }
    let tools = tools_of(&receipt.value("tools"));
    if !tools.is_empty() {
        result.put("tools", json!(tools));
        if let Some(more) = receipt
            .value("tools_omitted")
            .as_i64()
            .filter(|more| *more > 0)
        {
            result.put("tools_omitted", more);
        }
    }
    result
}

/// The receipt that a member gave. `tui_gateway.hosted_room_driver:_receipt_from` of Hermes.
pub(super) fn receipt_of(receipt: &Dictionary, id: &str, generation: i64) -> Receipt {
    let is_settled = receipt.value("status") == "settled";
    let own = receipt.some("settlement_id").cloned();
    Record {
        class: CLASS.to_owned(),
        fields: End {
            status: if is_settled { "settled" } else { "failed" }.to_owned(),
            settlement_id: own.unwrap_or_else(|| reply_id(id, generation).into()),
            result: short(receipt).into(),
        },
    }
}

fn reply_id(id: &str, generation: i64) -> String {
    format!("reply:{id}:{generation}")
}

/// The receipt of a lost attempt, when the member had its answer and did not only drop it.
/// `tui_gateway.hosted_room_driver:discarded_receipt` of Hermes.
pub(in crate::gateway::automation::rooms) fn discarded(
    result: &Dictionary,
    id: &str,
    generation: i64,
) -> Option<Receipt> {
    let status = result.value("status");
    let has_answer = status
        .as_str()
        .is_some_and(|status| ENDED.contains(&status));
    has_answer.then(|| receipt_of(result, id, generation))
}

/// The receipt of one attempt in the messages of a chat.
/// `tui_gateway.hosted_room_driver:_find_terminal_receipt` of Hermes.
pub(super) fn find(history: &[Value], id: &str, generation: i64) -> Option<Receipt> {
    let message = history
        .iter()
        .rev()
        .filter_map(Dictionary::of)
        .find(|message| {
            let status = message.value("status");
            message.value("task_id") == id
                && equal(&message.value("execution_generation"), &generation.into())
                && message.value("role") == "assistant"
                && status
                    .as_str()
                    .is_some_and(|status| ENDED.contains(&status))
        })?;
    let own = message.value("message_id");
    let own = own.as_str().filter(|id| !id.is_empty());
    let own = own.map_or_else(|| reply_id(id, generation), str::to_owned);
    let mut receipt = Dictionary::default();
    receipt.put("message_id", own.clone());
    receipt.put("text", message.value("content"));
    receipt.put("tools", message.value("tools"));
    receipt.put("tools_omitted", message.value("tools_omitted"));
    Some(Record {
        class: CLASS.to_owned(),
        fields: End {
            status: str_of(&message.value("status")),
            settlement_id: own.into(),
            result: short(&receipt).into(),
        },
    })
}

/// Whether the chat of the member works on something. `tui_gateway.hosted_room_driver:_info_active` of Hermes.
pub(super) fn is_active(info: &Dictionary) -> bool {
    let active = info.named("active").or_else(|| info.named("running"));
    active.is_some_and(is_true)
}

/// Whether it works on this turn. A member can also say nothing about the turn, and then `must_say` decides.
/// `tui_gateway.hosted_room_driver:_info_is_active_for` of Hermes.
pub(super) fn is_active_for(info: &Dictionary, id: &str, must_say: bool) -> bool {
    let task = info.value("task_id");
    is_active(info) && (task == id || (!must_say && task.is_null()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(generation: i64, text: &str) -> Value {
        json!({"role": "assistant", "status": "settled", "task_id": "t", "content": text,
            "execution_generation": generation, "message_id": "m"})
    }

    #[test]
    fn a_receipt_belongs_to_one_attempt() {
        let history = [
            message(1, "old"),
            message(2, "new"),
            json!({"role": "user"}),
        ];
        let found = |generation| {
            find(&history, "t", generation).map(|end| end.fields.result["text"].clone())
        };
        assert_eq!(found(1), Some("old".into()));
        assert_eq!(found(2), Some("new".into()));
        assert_eq!(found(3), None);
    }

    #[test]
    fn a_long_answer_ends_with_a_note() {
        let (text, is_cut) = cut(&"ä".repeat(60), 100);
        assert!(is_cut && text.ends_with(CUT) && text.len() <= 100);
        assert_eq!(cut("long text", 3), (CUT.trim().to_owned(), true));
        assert_eq!(cut("text", 4), ("text".to_owned(), false));
    }

    #[test]
    fn a_member_that_says_nothing_about_its_turn_can_still_work_on_it() {
        let info = Dictionary::of(&json!({"running": true})).unwrap();
        assert!(is_active_for(&info, "t", false));
        assert!(!is_active_for(&info, "t", true));
    }

    #[test]
    fn an_outcome_is_a_word_or_a_receipt() {
        assert!(matches!(
            serde_json::from_value(json!(true)),
            Ok(Outcome::IsStopped(true))
        ));
        let receipt = receipt_of(&Dictionary::default(), "t", 1);
        assert!(matches!(
            serde_json::from_value(json!(receipt)),
            Ok(Outcome::Ended(_))
        ));
    }
}
