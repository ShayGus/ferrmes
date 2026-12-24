//! How `wire.py` writes the values of Python that JSON does not have.

use std::{path::PathBuf, sync::LazyLock};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::Error,
    ser::{SerializeMap, SerializeSeq},
};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::python::{self, is_exact, str_of};

use super::HermesError;

/// The end of the names of [`NEW`] and its like. Nobody outside of this process knows it. So a JSON text from outside
/// that goes through Rust cannot make Python call a function.
pub static SECRET: LazyLock<String> = LazyLock::new(|| format!(" {}", Uuid::new_v4().simple()));
/// `{NEW: "aiohttp.web:Response", "args": [...], "named": {...}}` is what this call gives.
pub static NEW: LazyLock<String> = LazyLock::new(|| format!("$new{}", *SECRET));
pub static ARGUMENT: LazyLock<String> = LazyLock::new(|| format!("$arg{}", *SECRET));
pub static NAME: LazyLock<String> = LazyLock::new(|| format!("$name{}", *SECRET));
pub static NEED: LazyLock<String> = LazyLock::new(|| format!("$need{}", *SECRET));

/// An object that stays in Python. Rust can call its methods with [`super::Call::python`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Object {
    Of {
        id: u64,
    },
    /// What the function got as this argument, or a field of it, such as `event.source`.
    Argument {
        name: String,
    },
    /// A name of a module, such as `agent.i18n:t`.
    Name {
        name: String,
    },
    /// Something that the function needs, such as `:_BRIDGE_SESSION_DIRS`.
    Need {
        name: String,
    },
}

impl Serialize for Object {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut object = to.serialize_map(Some(1))?;
        match self {
            Self::Of { id } => object.serialize_entry("$ref", id),
            Self::Argument { name } => object.serialize_entry(ARGUMENT.as_str(), name),
            Self::Name { name } => object.serialize_entry(NAME.as_str(), name),
            Self::Need { name } => object.serialize_entry(NEED.as_str(), name),
        }?;
        object.end()
    }
}

impl<'de> Deserialize<'de> for Object {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut parts = Map::deserialize(from)?.into_iter();
        match (parts.next(), parts.next()) {
            (Some((mark, Value::Number(id))), None) if mark == "$ref" => {
                id.as_u64().map(|id| Self::Of { id })
            }
            (Some((mark, Value::String(name))), None) => match mark {
                mark if mark == "$class" || mark == *NAME => Some(Self::Name { name }),
                mark if mark == *ARGUMENT => Some(Self::Argument { name }),
                mark if mark == *NEED => Some(Self::Need { name }),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| D::Error::custom("this is no object of Python"))
    }
}

impl Object {
    pub fn argument(name: &str) -> Self {
        let name = name.to_owned();
        Self::Argument { name }
    }

    pub fn name(name: &str) -> Self {
        let name = name.to_owned();
        Self::Name { name }
    }

    pub fn need(name: &str) -> Self {
        let name = name.to_owned();
        Self::Need { name }
    }
}

impl From<Object> for Value {
    fn from(object: Object) -> Self {
        // To write a name or a number as JSON cannot fail.
        serde_json::to_value(object).unwrap_or_default()
    }
}

/// A `Path`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HermesPath {
    #[serde(rename = "$path")]
    pub path: PathBuf,
}

/// A `Path` or its text.
#[derive(Clone, Debug, Deserialize)]
#[serde(from = "PathOrText")]
pub struct AnyPath(pub PathBuf);

#[derive(Deserialize)]
#[serde(untagged)]
enum PathOrText {
    Path(HermesPath),
    Text(PathBuf),
}

impl From<PathOrText> for AnyPath {
    fn from(path: PathOrText) -> Self {
        match path {
            PathOrText::Path(HermesPath { path }) | PathOrText::Text(path) => Self(path),
        }
    }
}

/// A `tuple`. `T` is a Rust tuple or a `Vec`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
pub struct Tuple<T> {
    #[serde(rename = "$tuple")]
    pub items: T,
}

/// The things in a `list` or in a `tuple`, for a step that takes both.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(from = "ListOrTuple<T>")]
pub struct Items<T>(pub Vec<T>);

#[derive(Deserialize)]
#[serde(untagged)]
enum ListOrTuple<T> {
    List(Vec<T>),
    Tuple(Tuple<Vec<T>>),
}

impl<T> From<ListOrTuple<T>> for Items<T> {
    fn from(items: ListOrTuple<T>) -> Self {
        match items {
            ListOrTuple::List(items) | ListOrTuple::Tuple(Tuple { items }) => Self(items),
        }
    }
}

/// A `set` or a `frozenset`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Set<T> {
    #[serde(rename = "$set")]
    pub items: Vec<T>,
    #[serde(rename = "frozen", default)]
    pub is_frozen: bool,
}

/// A member of an enumeration.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Member<T> {
    /// The module and the class, such as `gateway.config:Platform`.
    #[serde(rename = "$enum")]
    pub class: String,
    #[serde(rename = "v")]
    pub value: T,
}

/// A record: a dataclass or a named tuple.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Record<T> {
    /// The module and the class, such as `gateway.session:SessionSource`.
    #[serde(rename = "$")]
    pub class: String,
    #[serde(rename = "f")]
    pub fields: T,
}

/// The `bytes` of Python.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireBytes {
    #[serde(rename = "$bytes")]
    text: String,
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let WireBytes { text } = WireBytes::deserialize(from)?;
        BASE64_STANDARD
            .decode(text)
            .map(Self)
            .map_err(Error::custom)
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let text = BASE64_STANDARD.encode(&self.0);
        WireBytes { text }.serialize(to)
    }
}

/// A value that came from a JSON text or from a config file, for example the body of a request.
///
/// The names in it can begin with `$`, as those of the wire do. A number that needs more than 64 bits is refused,
/// because `serde_json` would round it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plain(pub Value);

impl<'de> Deserialize<'de> for Plain {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        plain(Value::deserialize(from)?)
            .map(Self)
            .ok_or_else(|| D::Error::custom("this is no value of JSON"))
    }
}

fn plain(value: Value) -> Option<Value> {
    match value {
        Value::Array(items) => items.into_iter().map(plain).collect(),
        Value::Object(mut map) if map.contains_key("$map") => {
            let Value::Array(pairs) = map.remove("$map")? else {
                return None;
            };
            let pairs = pairs.into_iter().map(|pair| {
                let (name, value) = serde_json::from_value(pair).ok()?;
                Some((name, plain(value)?))
            });
            pairs.collect::<Option<Map<_, _>>>().map(Value::Object)
        }
        Value::Object(map) if map.keys().any(|name| name.starts_with('$')) => None,
        Value::Object(map) => map
            .into_iter()
            .map(|(name, value)| Some((name, plain(value)?)))
            .collect::<Option<Map<_, _>>>()
            .map(Value::Object),
        Value::Number(_) if !is_exact(&value) => None,
        other => Some(other),
    }
}

impl Serialize for Plain {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        PlainRef(&self.0).serialize(to)
    }
}

/// The JSON of the wire, for an answer to Python.
impl From<Plain> for Value {
    fn from(value: Plain) -> Self {
        // To write a value of JSON as JSON cannot fail.
        serde_json::to_value(value).unwrap_or_default()
    }
}

/// A [`Plain`] value that something else owns.
pub struct PlainRef<'a>(pub &'a Value);

impl Serialize for PlainRef<'_> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Array(items) => {
                let mut list = to.serialize_seq(Some(items.len()))?;
                for item in items {
                    list.serialize_element(&PlainRef(item))?;
                }
                list.end()
            }
            Value::Object(map) if map.keys().any(|name| name.starts_with('$')) => {
                let pairs: Vec<_> = map
                    .iter()
                    .map(|(name, value)| (name, PlainRef(value)))
                    .collect();
                let mut tagged = to.serialize_map(Some(1))?;
                tagged.serialize_entry("$map", &pairs)?;
                tagged.end()
            }
            Value::Object(map) => {
                let mut object = to.serialize_map(Some(map.len()))?;
                for (name, value) in map {
                    object.serialize_entry(name, &PlainRef(value))?;
                }
                object.end()
            }
            other => other.serialize(to),
        }
    }
}

/// A value of Python for a JSON text, as `json.dumps` reads it: a tuple is a list, a member of an enumeration is its
/// value, and each key is a text. `json.dumps` refuses all other values that JSON does not have.
pub fn dumped(value: Value) -> Result<Value, HermesError> {
    let refused = |class: &str| {
        let class = class.rsplit([':', '.']).next().unwrap_or_default();
        let text = format!("Object of type {class} is not JSON serializable");
        HermesError::new("builtins:TypeError", text)
    };
    match value {
        Value::Array(items) => items.into_iter().map(dumped).collect(),
        Value::Object(content) => {
            let Some(tag) = content.keys().next().filter(|tag| tag.starts_with('$')) else {
                let parts = content
                    .into_iter()
                    .map(|(key, value)| Ok((key, dumped(value)?)));
                return parts
                    .collect::<Result<Map<_, _>, HermesError>>()
                    .map(Value::Object);
            };
            match (tag.as_str(), &content[tag]) {
                ("$tuple", Value::Array(items)) => items.iter().cloned().map(dumped).collect(),
                ("$map", Value::Array(pairs)) => {
                    let pairs = pairs.iter().map(|pair| {
                        let key = match dumped(pair[0].clone())? {
                            Value::String(key) => key,
                            Value::Null => "null".to_owned(),
                            Value::Bool(key) => key.to_string(),
                            key @ Value::Number(_) => str_of(&key),
                            _ => return Err(refused("tuple")),
                        };
                        Ok((key, dumped(pair[1].clone())?))
                    });
                    pairs.collect::<Result<Map<_, _>, _>>().map(Value::Object)
                }
                ("$enum", _) => dumped(content["v"].clone()),
                ("$", class) => Err(refused(class.as_str().unwrap_or_default())),
                ("$time", _) => Err(refused("datetime")),
                ("$path", _) => Err(refused("PosixPath")),
                ("$bytes", _) => Err(refused("bytes")),
                ("$set", _) => Err(refused("set")),
                _ => Err(refused("object")),
            }
        }
        other => Ok(other),
    }
}

/// Whether Python takes the value for true, as in `if value:`.
pub fn is_true(value: &Value) -> bool {
    match value {
        Value::Object(content) => match content.iter().next() {
            None => false,
            Some((tag, items)) if ["$tuple", "$set", "$map", "$bytes"].contains(&tag.as_str()) => {
                is_true(items)
            }
            Some(_) => true,
        },
        plain => python::is_true(plain),
    }
}

/// Whether the value is this word. A member of an enumeration of texts counts as its text.
pub fn is_word(value: &Value, word: &str) -> bool {
    value
        .get("v")
        .filter(|_| value.get("$enum").is_some())
        .unwrap_or(value)
        == word
}

/// The text of `str(value)`. `None` is a value with many parts or an object, which only Python can write.
pub fn to_text(value: &Value) -> Option<String> {
    let has_parts = match value {
        Value::Object(content) => !content.contains_key("$float"),
        value => value.is_array(),
    };
    (!has_parts).then(|| str_of(value))
}

/// A dictionary with texts as keys. Another dictionary has the form `{"$map": ...}`, and this type refuses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dict(pub Map<String, Value>);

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
pub fn members(value: &Value) -> Option<&Vec<Value>> {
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
pub struct AnyText(pub String);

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
pub struct Truth(pub bool);

impl<'de> Deserialize<'de> for Truth {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(is_true(&Value::deserialize(deserializer)?)))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_plain_value_keeps_the_names_with_a_dollar() {
        let wire = json!({"a": [{"$map": [["$ref", {"b": 1}], ["c", 0.1]]}]});
        let value: Plain = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(value.0, json!({"a": [{"$ref": {"b": 1}, "c": 0.1}]}));
        assert_eq!(serde_json::to_value(&value).unwrap(), wire);
    }

    #[test]
    fn a_plain_value_is_never_an_object_of_python_or_a_rounded_number() {
        for other in [
            r#"{"$ref": 7}"#,
            r#"[{"$tuple": []}]"#,
            r#"{"$map": [[1, 2]]}"#,
            "100000000000000000000",
        ] {
            assert!(serde_json::from_str::<Plain>(other).is_err(), "{other}");
        }
    }
}
