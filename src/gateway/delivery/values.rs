//! What Hermes does with values that can have any type.

use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

pub(super) use crate::gateway::rules::values::is_true;
use crate::gateway::rules::{Call, values::to_text};

/// `str(value)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Text(pub(super) String);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = to_text(&Value::deserialize(deserializer)?);
        text.map(Self)
            .ok_or_else(|| D::Error::custom("only Python can write it"))
    }
}

/// The content of a dictionary. An object of another kind has a name with `$`, see `wire.py`.
pub(super) fn dictionary(value: &Value) -> Option<&Map<String, Value>> {
    value
        .as_object()
        .filter(|fields| !fields.keys().any(|name| name.starts_with('$')))
}

/// A parameter of any type, or `None` for a value that Rust cannot hold, such as half of a surrogate pair.
pub(super) fn any(call: &Call, name: &str) -> Option<Value> {
    call.get(name)
}
