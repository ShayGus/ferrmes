//! The form of a receipt: the file that says what became of a message to a bot.

use std::path::Path;

use serde_json::{Value, json};

use super::is_delivery_id;
use crate::gateway::{
    access::{
        ask::Done,
        dictionary::{Dictionary, is_dictionary},
    },
    automation::tools::refusal,
    python::repr,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Tuple},
    },
};

/// The message that asks for a delivery, apart from its id.
#[derive(Clone)]
pub(super) struct Asked {
    pub(super) message: Value,
    pub(super) author: Value,
    pub(super) category: Value,
}

const SHAPE: &str = "gateway.session_bot:_record_shape_error";
const PINNED: [&str; 3] = ["profile_home", "session_id", "principal_id"];
const ADMITTED: [&str; 4] = ["admission_id", "profile_home", "session_id", "principal_id"];
const STATUSES: [&str; 7] = [
    "canonical",
    "queued",
    "claimed",
    "ambiguous",
    "settled",
    "failed",
    "cancelled",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_bot:_canonical_record_error",
        &[],
        |_call, path: HermesPath, record: Dictionary, required_strings: Tuple<Vec<String>>| {
            wrong_record(&path.path, &record, &required_strings.items)
        }
    ),
    flow!(SHAPE, |call, path: HermesPath, record: Dictionary| async {
        wrong_shape(&Live::name(call, SHAPE), &path, &record).await
    }),
    plain!(
        "gateway.session_bot:_is_pre_admission_pin",
        &[],
        |_call, path: HermesPath, record: Dictionary| is_pin(&path.path, &record)
    ),
    plain!(
        "gateway.session_bot:_legacy_order",
        &[],
        |_call, path: HermesPath, record: Dictionary| {
            let (order, name) = order(&path.path, &record);
            let order = order.map_or_else(|| json!({"$float": "-inf"}), Value::from);
            Tuple {
                items: (order, name),
            }
        }
    ),
    flow!(
        "gateway.session_bot:_refused_answer",
        |_call, record: Dictionary| async { refused(&record) }
    ),
    plain!(
        "gateway.session_bot:_retry_identity",
        &[],
        |_call, key: String| { retry_name(&key) }
    ),
    flow!(
        "gateway.session_bot:_require_same_delivery",
        |call, record: Dictionary, message: Value, author: Value, category: Value| async {
            let asked = Asked {
                message,
                author,
                category,
            };
            must_be_same(&record, &Live::argument(call, "actor"), &asked).await
        }
    )
    .keeps(&["actor"]),
];

/// The name of the one new attempt that a delivery gets after an error of the model provider.
pub(super) fn retry_name(key: &str) -> String {
    format!("bot:{key}:retry")
}

/// Why nobody may use this receipt of a delivery that the queue took.
fn wrong_record(path: &Path, record: &Dictionary, required: &[impl AsRef<str>]) -> Option<String> {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    let id = record.named("delivery_id").and_then(Value::as_str);
    let Some(id) = id.filter(|id| Some(*id) == stem) else {
        return Some("delivery id does not match filename".to_owned());
    };
    if !is_delivery_id(id) {
        return Some("delivery id is invalid".to_owned());
    }
    let is_missing = |key: &&str| {
        let text = record.named(key).and_then(Value::as_str);
        text.is_none_or(str::is_empty)
    };
    let keys = required.iter().map(AsRef::as_ref);
    let missing: Vec<_> = keys.filter(is_missing).collect();
    if !missing.is_empty() {
        return Some(format!("missing canonical fields: {}", missing.join(", ")));
    }
    if !record.value("message").is_string() {
        return Some("message is not a string".to_owned());
    }
    let status = record.value("status");
    let is_known = status.as_str().is_some_and(|text| STATUSES.contains(&text));
    (!is_known).then(|| format!("unknown canonical status {}", repr(&status)))
}

/// Why nobody may use this receipt. It can be from the queue, refused, or from an older Hermes.
pub(super) async fn wrong_shape(
    near: &Live<'_>,
    path: &HermesPath,
    record: &Dictionary,
) -> Done<Option<String>> {
    let is_admitted = record.has("admission_id");
    if record.value("refused") == true && !is_admitted {
        if record.value("status") != "failed" {
            return Ok(Some("refused receipt is not failed".to_owned()));
        }
        return Ok(wrong_record(&path.path, record, &PINNED));
    }
    if is_admitted || record.value("status") == "canonical" || record.has("principal_id") {
        return Ok(wrong_record(&path.path, record, &ADMITTED));
    }
    if record.has("owner") {
        let find = "bots.live_delivery:_ticket_shape_error";
        return near.function(find, (path, record)).await;
    }
    Ok(Some("unknown receipt schema".to_owned()))
}

/// Whether this is the pin that the door writes before it asks the queue.
fn is_pin(path: &Path, record: &Dictionary) -> bool {
    record.value("status") == "ambiguous"
        && !record.has("admission_id")
        && !record.has("refused")
        && wrong_record(path, record, &PINNED).is_none()
}

/// The place of an old ticket in its queue. `None` comes before each number.
pub(super) fn order(path: &Path, record: &Dictionary) -> (Option<i64>, String) {
    let order = record
        .named("sequence")
        .or_else(|| record.named("created_at"));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match order.and_then(Value::as_i64) {
        Some(order) => (Some(order), name.into_owned()),
        None => (None, String::new()),
    }
}

/// What a sender hears about a delivery that nobody took.
pub(super) fn refused(record: &Dictionary) -> Done<Dictionary> {
    let keys = [
        "status",
        "refused",
        "delivery_id",
        "profile_home",
        "session_id",
        "message",
        "reply",
        "error",
        "reason",
    ];
    let mut answer = Dictionary::default();
    for key in keys {
        let value = record.named(key).cloned();
        let value = value.ok_or_else(|| HermesError::new("builtins:KeyError", key))?;
        answer.put(key, value);
    }
    Ok(answer)
}

/// One id is one delivery: the same text from the same sender.
pub(super) async fn must_be_same(record: &Dictionary, actor: &Live<'_>, asked: &Asked) -> Done<()> {
    let is_same = "gateway.owner_identity:same_owner";
    let subject: Value = actor.field("subject").await?;
    let category = record.named("notification_category").cloned();
    let is_same = record.value("message") == asked.message
        && actor
            .function::<bool>(is_same, (record.value("principal_id"), subject))
            .await?
        && record.value("author") == asked.author
        && category.unwrap_or_else(|| "result".into()) == asked.category;
    if is_same {
        Ok(())
    } else {
        Err(refusal("admission_conflict"))
    }
}

/// Whether a value is an author, as a dictionary.
pub(super) fn is_author(value: &Value) -> bool {
    is_dictionary(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn receipt(rows: &Value) -> Dictionary {
        let mut record = Dictionary::of(&json!({
            "delivery_id": KEY, "profile_home": "/home/a", "session_id": "s", "principal_id": "p",
            "message": "hello", "status": "ambiguous",
        }))
        .unwrap();
        record.update(Dictionary::of(rows).unwrap());
        record
    }

    #[test]
    fn only_a_receipt_without_an_answer_of_the_queue_is_a_pin() {
        let path = Path::new("/box").join(format!("{KEY}.json"));
        assert!(is_pin(&path, &receipt(&json!({}))));
        assert!(!is_pin(&path, &receipt(&json!({"admission_id": "a"}))));
        assert!(!is_pin(&path, &receipt(&json!({"status": "queued"}))));
        assert!(!is_pin(Path::new("/box/other.json"), &receipt(&json!({}))));
    }

    #[test]
    fn a_wrong_receipt_says_why() {
        let path = Path::new("/box").join(format!("{KEY}.json"));
        let wrong = |rows| wrong_record(&path, &receipt(&rows), &PINNED).unwrap();
        assert_eq!(
            wrong(json!({"session_id": "", "principal_id": 4})),
            "missing canonical fields: session_id, principal_id"
        );
        assert_eq!(
            wrong(json!({"status": "odd"})),
            "unknown canonical status 'odd'"
        );
    }

    #[test]
    fn a_pin_without_a_number_is_before_each_ticket() {
        let path = Path::new("/box/b.json");
        let none = order(path, &receipt(&json!({"sequence": true})));
        let first = order(path, &receipt(&json!({"created_at": -4})));
        let second = order(path, &receipt(&json!({"sequence": 7, "created_at": 1})));
        assert!(none < first && first < second);
    }
}
