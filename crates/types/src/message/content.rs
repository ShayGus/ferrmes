use serde::{Serialize, Serializer};
use serde_json::{Map, Number, Value};

/// What a message says. Hermes accepts each JSON value here, and each one has its own stored form.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Content {
    /// For example an answer that only calls tools.
    #[default]
    Empty,
    Text(String),
    /// Texts, pictures and other parts, as the provider defines them.
    Parts(Vec<Value>),
    Object(Map<String, Value>),
    /// Scalar integer content must fit into a signed 64-bit integer when saved to the database.
    Number(Number),
    Bool(bool),
}

impl From<Value> for Content {
    fn from(value: Value) -> Self {
        match value {
            Value::Null => Self::Empty,
            Value::String(text) => Self::Text(text),
            Value::Array(parts) => Self::Parts(parts),
            Value::Object(object) => Self::Object(object),
            Value::Number(number) => Self::Number(number),
            Value::Bool(is_true) => Self::Bool(is_true),
        }
    }
}

impl From<String> for Content {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Content {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

/// The JSON value that the content came from.
impl Serialize for Content {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Empty => serializer.serialize_unit(),
            Self::Text(text) => serializer.serialize_str(text),
            Self::Parts(parts) => parts.serialize(serializer),
            Self::Object(object) => object.serialize(serializer),
            Self::Number(number) => number.serialize(serializer),
            Self::Bool(is_true) => serializer.serialize_bool(*is_true),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_json_value_comes_back_as_it_was() {
        for value in [
            json!(null),
            json!("text"),
            json!([{"type": "text", "text": "a"}]),
            json!({"b": 1, "a": 2}),
            json!(1.5),
            json!(false),
        ] {
            let content = Content::from(value.clone());
            assert_eq!(serde_json::to_value(content).unwrap(), value);
        }
    }
}
