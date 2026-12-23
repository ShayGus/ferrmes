//! One message in the queue of the database.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::Step,
    commands::step::refusal,
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple, is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_authority:admission_row",
        &[],
        |call, record: Value| row_of(record)
    ),
    plain!(
        "gateway.session_operator:is_viewer_input",
        &[],
        |call, row: Dict| Input::of(&row.0)?.is_from_viewer()?
    ),
    flow!(
        "gateway.session_operator:check_local_input",
        |call, row: Dict| async { check_local(call, &row.0).await }
    ),
    plain!(
        "gateway.session_queue_hold:queue_order",
        &[],
        |call, row: Dict| place_of(&row.0)?.for_python()
    ),
    plain!(
        "gateway.session_queue_hold:next_queued",
        &[],
        |call, pending: Vec<Dict>| next(pending)?
    ),
    plain!(
        "gateway.session_queue_batch:claimed_goal_reply",
        &[],
        |call, row: Dict| {
            let row = row.0;
            if let Some(reply) = row.get("goal_reply") {
                reply.clone()
            } else {
                let is_batch = row.get("batch_ids").is_some_and(is_true);
                let place = row.get("seq").filter(|_| !is_batch);
                let items = place.map(|place| {
                    let text = Input::of(&row)?.payload.get("text")?;
                    Some(Tuple {
                        items: (place, text),
                    })
                });
                let items: Vec<_> = match items {
                    Some(reply) => vec![reply?],
                    None => Vec::new(),
                };
                serde_json::to_value(Tuple { items }).ok()?
            }
        }
    ),
];

/// The fields of a message that a person wrote at this computer. Other programs that write into the queue have their
/// own fields.
const LOCAL_FIELDS: [&str; 9] = [
    "text",
    "attachments_v1",
    "finite",
    "unattended",
    "hermes_launched",
    "surface_v1",
    "display_v1",
    "cli_turn_v1",
    "kanban_card_v1",
];

/// A row of the queue. `payload` is what the sender gave.
#[derive(Clone, Copy)]
pub(super) struct Input<'a> {
    pub(super) row: &'a Map<String, Value>,
    pub(super) payload: &'a Map<String, Value>,
}

impl<'a> Input<'a> {
    /// `None` is a row that only Python can read.
    pub(super) fn of(row: &'a Map<String, Value>) -> Option<Self> {
        let payload = row.get("payload")?.as_object()?;
        Some(Self { row, payload })
    }

    /// Whether a person wrote it in a client, and no program put it into the queue.
    pub(super) fn is_from_viewer(self) -> Option<bool> {
        let id = str_of(self.row.get("request_id")?);
        Some(!id.starts_with("hosted:") && self.has_only_local_fields(true))
    }

    /// Whether it has a text, and no field that the message of a person does not have.
    pub(super) fn has_only_local_fields(self, may_be_operator: bool) -> bool {
        self.payload.contains_key("text")
            && self.payload.keys().all(|name| {
                LOCAL_FIELDS.contains(&name.as_str())
                    || (may_be_operator && name == "local_operator_v1")
            })
    }

    /// The text of the message. Each message has one.
    pub(super) fn text(self) -> Option<&'a str> {
        self.payload.get("text")?.as_str()
    }

    /// The notes of the program that put the message into the queue: the result of a tool in the background, a wake.
    /// The message of a person has none. A broken note counts as none.
    pub(super) fn automation(self) -> Option<&'a Map<String, Value>> {
        automation(self.payload)
    }

    /// The value of a field in one part of the payload, such as `cli_turn_v1`.
    pub(super) fn note(self, part: &str, name: &str) -> Option<&'a Value> {
        self.payload.get(part)?.get(name)
    }

    /// The same, but `None` for a value that Python does not take for true.
    pub(super) fn true_note(self, part: &str, name: &str) -> Option<&'a Value> {
        self.note(part, name).filter(|value| is_true(value))
    }
}

/// [`Input::automation`] of a payload.
pub(super) fn automation(payload: &Map<String, Value>) -> Option<&Map<String, Value>> {
    let native = payload.get("native_text_v1");
    [
        payload.get("local_automation_v1"),
        native.and_then(|native| native.get("automation")),
    ]
    .into_iter()
    .flatten()
    .find(|note| is_true(note))?
    .as_object()
}

/// Whether a field of the row has this word.
pub(super) fn field_is(row: &Map<String, Value>, field: &str, word: &str) -> bool {
    row.get(field).is_some_and(|value| is_word(value, word))
}

/// The place of a row: the running one, then a correction of a person, and then the others in their order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    is_queued: bool,
    is_ordinary: bool,
    number: i64,
}

impl Place {
    fn for_python(self) -> Tuple<(bool, bool, i64)> {
        Tuple {
            items: (self.is_queued, self.is_ordinary, self.number),
        }
    }
}

pub(super) fn place_of(row: &Map<String, Value>) -> Option<Place> {
    let is_queued = is_word(row.get("status")?, "queued");
    let number = match row.get("seq") {
        Some(number) => number.as_i64()?,
        None => 0,
    };
    Some(Place {
        is_queued,
        is_ordinary: is_queued && !field_is(row, "intent", "redirect"),
        number,
    })
}

/// The row that runs next, or a null. `None` means that only Python can say it.
pub(super) fn next(rows: Vec<Dict>) -> Option<Value> {
    let mut first: Option<(Place, Map<String, Value>)> = None;
    for Dict(row) in rows {
        let place = place_of(&row)?;
        if place.is_queued && first.as_ref().is_none_or(|(other, _)| place < *other) {
            first = Some((place, row));
        }
    }
    Some(first.map_or(Value::Null, |(_, row)| row.into()))
}

/// A record of the database as a row: a dictionary, without the parts that only the claim needs. `null` stays `null`.
pub(in crate::gateway::busy) fn row_of(record: Value) -> Value {
    let mut row = as_dictionary(record);
    if let Some(row) = row.as_object_mut() {
        row.shift_remove("queued_owner_epoch");
        row.shift_remove("batch");
    }
    row
}

/// `dataclasses.asdict(value)`.
fn as_dictionary(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().map(as_dictionary).collect(),
        Value::Object(mut content) => {
            if content.contains_key("$")
                && let Some(Value::Object(fields)) = content.shift_remove("f")
            {
                content = fields;
            }
            let content = content.into_iter();
            Value::Object(
                content
                    .map(|(name, value)| (name, as_dictionary(value)))
                    .collect(),
            )
        }
        other => other,
    }
}

/// [`row_of`] of a record that is in Python. `None` is a row that the database does not have any more.
pub(in crate::gateway::busy) async fn read(
    record: Option<&Live<'_>>,
) -> Step<Option<Map<String, Value>>> {
    let Some(record) = record else {
        return Ok(None);
    };
    match row_of(record.field("").await?) {
        Value::Object(row) => Ok(Some(row)),
        _ => Ok(None),
    }
}

/// Checks who wrote a message of a local client, before its turn starts.
async fn check_local(call: &Call, row: &Map<String, Value>) -> Step<()> {
    const MARK: &str = "local_operator_v1";
    let refused = || refusal("permission_denied");
    let owner = Live::argument(call, "authority");
    let payload = row.get("payload").and_then(Value::as_object);
    let payload = payload.ok_or_else(refused)?;
    let person = row.get("principal_id").unwrap_or(&Value::Null);
    let chat: Value = Live::argument(call, "ref").field("session_id").await?;
    if let Some(mark) = payload.get(MARK) {
        let profile: Value = owner.field("profile_id").await?;
        let expected = json!({"profile_id": profile, "session_id": chat, "principal_id": person});
        if *mark != expected {
            return Err(refused());
        }
    } else {
        let mut source = Live::optional(call, "source");
        if source.is_none() {
            let live = owner.part_of("sessions.__getitem__", [chat]).await?;
            source = live.child("source").await?;
        }
        let user: Value = match source {
            Some(source) => source.field("user_id").await?,
            None => Value::Null,
        };
        let is_same = owner.other("gateway.session_operator:same_owner");
        if !is_same.call::<bool>("", (user, person)).await? {
            return Err(refused());
        }
    }
    let is_known = |name: &String| LOCAL_FIELDS.contains(&name.as_str()) || name == MARK;
    if payload.contains_key("text") && payload.keys().all(is_known) {
        Ok(())
    } else {
        Err(refused())
    }
}
