//! How `wire.py` writes the values of Python that JSON does not have.

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use serde_json::{Map, Value};

use crate::gateway::python::float_text;

/// An object that stays in Python. Rust can call its methods with [`super::Call::python`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::gateway) enum Object {
    Of {
        #[serde(rename = "$ref")]
        id: u64,
    },
    /// What the function got as this argument, or a field of it, such as `event.source`.
    Argument {
        #[serde(rename = "$arg")]
        name: String,
    },
    /// A name of a module, such as `agent.i18n:t`.
    Name {
        #[serde(rename = "$class")]
        name: String,
    },
    /// Something that the function needs, such as `:_BRIDGE_SESSION_DIRS`.
    Need {
        #[serde(rename = "$need")]
        name: String,
    },
}

impl Object {
    pub(in crate::gateway) fn argument(name: &str) -> Self {
        let name = name.to_owned();
        Self::Argument { name }
    }

    pub(in crate::gateway) fn name(name: &str) -> Self {
        let name = name.to_owned();
        Self::Name { name }
    }

    pub(in crate::gateway) fn need(name: &str) -> Self {
        let name = name.to_owned();
        Self::Need { name }
    }
}

/// A `Path`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct HermesPath {
    #[serde(rename = "$path")]
    pub(in crate::gateway) path: PathBuf,
}

/// A `tuple`. `T` is a Rust tuple or a `Vec`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Tuple<T> {
    #[serde(rename = "$tuple")]
    pub(in crate::gateway) items: T,
}

/// A `set` or a `frozenset`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Set<T> {
    #[serde(rename = "$set")]
    pub(in crate::gateway) items: Vec<T>,
    #[serde(rename = "frozen", default)]
    pub(in crate::gateway) is_frozen: bool,
}

/// A member of an enumeration.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Member<T> {
    /// The module and the class, such as `gateway.config:Platform`.
    #[serde(rename = "$enum")]
    pub(in crate::gateway) class: String,
    #[serde(rename = "v")]
    pub(in crate::gateway) value: T,
}

/// A record: a dataclass or a named tuple.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Record<T> {
    /// The module and the class, such as `gateway.session:SessionSource`.
    #[serde(rename = "$")]
    pub(in crate::gateway) class: String,
    #[serde(rename = "f")]
    pub(in crate::gateway) fields: T,
}

/// Whether Python takes the value for true, as in `if value:`.
pub(in crate::gateway) fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(content) => match content.iter().next() {
            None => false,
            Some((tag, items)) if ["$tuple", "$set", "$map", "$bytes"].contains(&tag.as_str()) => {
                is_true(items)
            }
            Some(_) => true,
        },
    }
}

/// The text of `str(value)`. `None` is a value with many parts or an object, which only Python can write.
pub(in crate::gateway) fn to_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => match number.as_f64() {
            Some(number_with_point) if number.is_f64() => float_text(number_with_point),
            _ => number.to_string(),
        },
        Value::String(text) => text.clone(),
        // Not a number, or without end. JSON has no such numbers.
        Value::Object(content) => match content.get("$float") {
            Some(Value::String(number)) => number.clone(),
            _ => return None,
        },
        Value::Array(_) => return None,
    })
}

/// A dictionary with texts as keys. Another dictionary has the form `{"$map": ...}`, and this type refuses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gateway) struct Dict(pub(in crate::gateway) Map<String, Value>);

impl<'de> Deserialize<'de> for Dict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let content = Map::deserialize(deserializer)?;
        if content
            .keys()
            .next()
            .is_some_and(|key| key.starts_with('$'))
        {
            return Err(D::Error::custom("it is another kind of value"));
        }
        Ok(Self(content))
    }
}

/// The members of a list, a tuple or a set.
#[allow(dead_code, reason = "a new part of the port takes it when it needs it")]
pub(in crate::gateway) fn members(value: &Value) -> Option<&Vec<Value>> {
    match value {
        Value::Array(items) => Some(items),
        Value::Object(content) => match content.iter().next()? {
            (tag, Value::Array(items)) if tag == "$tuple" || tag == "$set" => Some(items),
            _ => None,
        },
        _ => None,
    }
}

/// The text of `str(value or "")`: a number becomes its digits, and nothing becomes an empty text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::gateway) struct AnyText(pub(in crate::gateway) String);

impl<'de> Deserialize<'de> for AnyText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if !is_true(&value) {
            return Ok(Self::default());
        }
        let text = to_text(&value).ok_or_else(|| D::Error::custom("only Python can write it"));
        text.map(Self)
    }
}

/// A value that is only a question: does Python take it for true?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "a new part of the port takes it when it needs it")]
pub(in crate::gateway) struct Truth(pub(in crate::gateway) bool);

impl<'de> Deserialize<'de> for Truth {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(is_true(&Value::deserialize(deserializer)?)))
    }
}
