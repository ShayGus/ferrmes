use rustpython_wtf8::Wtf8Buf;
use serde_json::Value;

use crate::Json;

/// What a message says. Hermes accepts each of these, and each one has its own stored form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Content {
    /// For example an answer that only calls tools.
    #[default]
    Empty,
    Text(String),
    /// Usually a list of texts, pictures and other parts, as the provider defines them.
    ///
    /// The database keeps a list or an object as JSON, and another value as its text. A whole number that is no part of
    /// a list or an object must fit into 64 bits with a sign.
    Json(Json),
    Bytes(Vec<u8>),
}

impl Content {
    /// `None` for bytes, which JSON does not have.
    #[must_use]
    pub fn into_json(self) -> Option<Json> {
        match self {
            Self::Empty => Some(Value::Null.into()),
            Self::Text(text) => Some(text.as_str().into()),
            Self::Json(json) => Some(json),
            Self::Bytes(_) => None,
        }
    }
}

/// `null` is no content, and a string is a text. A string with half of a surrogate pair stays JSON.
impl From<Json> for Content {
    fn from(json: Json) -> Self {
        if json.is_null() {
            return Self::Empty;
        }
        match json.to_text().map(Wtf8Buf::into_string) {
            Some(Ok(text)) => Self::Text(text),
            _ => Self::Json(json),
        }
    }
}

impl From<Value> for Content {
    fn from(value: Value) -> Self {
        Json::from(value).into()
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_json_value_becomes_the_simplest_content() {
        assert_eq!(Content::from(json!(null)), Content::Empty);
        assert_eq!(Content::from(json!("é")), Content::from("é"));
        for text in [r#"[{"type": "text"}]"#, "{}", "1.5", "false", r#""\ud800""#] {
            let json = Json::parse(text).unwrap();
            assert_eq!(Content::from(json.clone()), Content::Json(json));
        }
    }
}
