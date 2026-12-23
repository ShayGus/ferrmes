//! The cursor of a client: the place in a chat where its next page begins.

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::picker::{BASE64, MAX_CURSOR};
use crate::gateway::{python::json_dumps, rules::values::Tuple};

/// The first part of a cursor. A cursor of the older form does not say which parts of the chat its page showed.
const TAG: &str = "t4";
const OLDER_TAG: &str = "t3";

/// The end of a chat from which a client reads.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Order {
    Oldest,
    Latest,
}

/// Who reads what, as `(session_id, subagent_id, order)`. A cursor works only for the same reader.
pub(super) type Reader = Tuple<(String, Option<String>, Order)>;

/// The place of a message: where the read orders it, and the id of the first row that it had in the database. With
/// `sent`, the page ended between the summaries before the message and the message itself.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(from = "Tuple<Vec<i64>>", into = "Tuple<Vec<i64>>")]
pub(super) struct Key {
    pub(super) position: i64,
    pub(super) durable: i64,
    pub(super) sent: Option<i64>,
}

impl From<Tuple<Vec<i64>>> for Key {
    fn from(parts: Tuple<Vec<i64>>) -> Self {
        let part = |index: usize| parts.items.get(index).copied();
        Self {
            position: part(0).unwrap_or_default(),
            durable: part(1).unwrap_or_default(),
            sent: part(2),
        }
    }
}

impl From<Key> for Tuple<Vec<i64>> {
    fn from(key: Key) -> Self {
        let items = [Some(key.position), Some(key.durable), key.sent];
        Self {
            items: items.into_iter().flatten().collect(),
        }
    }
}

/// How many messages the chat had, how many were taken back, and how often it changed.
pub(super) type State = Tuple<[i64; 3]>;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Cursor {
    /// `None` is the start of the chat.
    pub(super) key: Option<Key>,
    /// The part of the chat that the page showed.
    pub(super) segment: Option<Value>,
    /// The newest row that the pages showed until now.
    pub(super) through: Option<i64>,
    pub(super) state: Option<State>,
    /// Whether the page showed all parts of the chat. The older form of a cursor does not say it.
    pub(super) whole: Option<bool>,
}

/// A number that `sqlite` can hold and that is not negative.
fn number(value: &Value) -> Option<i64> {
    value.as_i64().filter(|number| *number >= 0)
}

impl Cursor {
    pub(super) fn write(&self, reader: &Reader) -> serde_json::Result<String> {
        let (chat, helper, order) = &reader.items;
        let key = self.key.map(|key| Tuple::from(key).items);
        let state = self.state.as_ref().map(|state| state.items);
        let parts = (
            TAG,
            chat,
            helper,
            order,
            key.unwrap_or_default(),
            &self.segment,
            self.through,
            state,
            self.whole,
        );
        json_dumps(&parts).map(|text| BASE64.encode(text))
    }

    /// `None` means that this reader never got this cursor.
    pub(super) fn read(text: &str, reader: &Reader) -> Option<Self> {
        if text.chars().count() > MAX_CURSOR {
            return None;
        }
        let mut parts: Vec<Value> = serde_json::from_slice(&BASE64.decode(text).ok()?).ok()?;
        if parts.first()? == OLDER_TAG {
            parts[0] = TAG.into();
            parts.push(Value::Null);
        }
        let [
            tag,
            chat,
            helper,
            order,
            key,
            segment,
            through,
            state,
            whole,
        ] = <[Value; 9]>::try_from(parts).ok()?;
        let is_same_reader = [tag, chat, helper, order]
            == [
                TAG.into(),
                json!(reader.items.0),
                json!(reader.items.1),
                json!(reader.items.2),
            ];
        if !is_same_reader || !(whole.is_null() || whole.is_boolean()) {
            return None;
        }
        let numbers =
            |value: &Value| -> Option<Vec<i64>> { value.as_array()?.iter().map(number).collect() };
        let key = numbers(&key)?;
        let segment = match segment {
            Value::Null => None,
            Value::String(id) if !id.is_empty() => Some(Value::String(id)),
            _ => return None,
        };
        let is_start = key.is_empty();
        if !(matches!(key.len(), 2 | 3) || is_start) || key.get(2) == Some(&0) {
            return None;
        }
        let mut cursor = Self {
            key: (!is_start).then(|| Tuple { items: key }.into()),
            segment,
            through: None,
            state: None,
            whole: whole.as_bool(),
        };
        match reader.items.2 {
            Order::Oldest => {
                cursor.segment.as_ref()?;
                cursor.through = Some(number(&through)?);
                let items = numbers(&state)?.try_into().ok()?;
                cursor.state = Some(Tuple { items });
            }
            Order::Latest => {
                let is_good = through.is_null()
                    && state.is_null()
                    && !is_start
                    && (cursor.segment.is_none() || cursor.whole == Some(false));
                if !is_good {
                    return None;
                }
            }
        }
        Some(cursor)
    }
}
