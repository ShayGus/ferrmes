//! Values as Python reads them where Hermes does not check their type.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::gateway::rules::values::{Set, Tuple, is_true};

/// The text of `str(value or "")`.
pub(super) fn text(value: &Value) -> String {
    match value {
        value if !is_true(value) => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(_) => "True".to_owned(),
        value => value.to_string(),
    }
}

/// A field that is a text or `None`. Some tests and old files have a number there.
pub(super) fn optional_text<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Null => None,
        Value::String(text) => Some(text),
        value => Some(value.to_string()),
    })
}

/// A field that counts as `true` or as `false`.
pub(super) fn truth<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Value::deserialize(from).map(|value| is_true(&value))
}

/// The members of a list, a tuple or a set, where it does not matter which one it is.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Items<T> {
    List(Vec<T>),
    Tuple(Tuple<Vec<T>>),
    Set(Set<T>),
}

impl<T> Items<T> {
    pub(super) fn into_vec(self) -> Vec<T> {
        match self {
            Self::List(items) | Self::Tuple(Tuple { items }) | Self::Set(Set { items, .. }) => {
                items
            }
        }
    }
}
