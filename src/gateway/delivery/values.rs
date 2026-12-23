//! What Hermes does with values that can have any type.

use serde_json::{Map, Value};

use crate::gateway::rules::Call;
pub(super) use crate::gateway::rules::values::is_true;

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
