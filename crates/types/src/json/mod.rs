//! JSON, as the `json` module of Python has it.
//!
//! `state.db` has JSON from Python, and Python holds more than `serde_json::Value`: large integers, `NaN`, strings
//! with half of a surrogate pair, and thousands of levels. `serde_json`, `jiter`, `justjson` and `hifijson` refuse or
//! change at least one of these. So a [`Json`] is a text: exactly the one that `json.dumps` writes for the value.

mod bytes;
mod object;
mod parse;
mod pretty;
mod write;

use std::{borrow::Borrow, fmt};

use rustpython_wtf8::{Wtf8, Wtf8Buf};

pub use bytes::decode as decode_json_text;
pub use object::JsonObject;
pub use write::float as python_float;

/// A JSON value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Json(String);

/// Why Python cannot read a text as JSON. The texts are those of Python.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JsonError {
    /// The lines and columns count from 1, and the characters from 0.
    #[error("{what}: line {line} column {column} (char {place})")]
    Syntax {
        what: &'static str,
        line: usize,
        column: usize,
        place: usize,
    },
    /// A whole number is too long. Hermes handles this in another way than [`Syntax`](Self::Syntax).
    #[error(
        "Exceeds the limit (4300 digits) for integer string conversion: value has {0} digits; use \
         sys.set_int_max_str_digits() to increase the limit"
    )]
    TooManyDigits(usize),
    #[error("the bytes are not text")]
    NotText,
    /// The value is no text and no bytes, so there is nothing to read.
    #[error("the JSON object must be str, bytes or bytearray")]
    NoText,
}

impl Json {
    /// `json.loads(text)`.
    ///
    /// # Errors
    ///
    /// If Python cannot read the text.
    pub fn parse(text: &str) -> Result<Self, JsonError> {
        Self::parse_wtf8(Wtf8::new(text))
    }

    /// Like [`parse`](Self::parse), for a text that can have half of a surrogate pair.
    ///
    /// # Errors
    ///
    /// If Python cannot read the text.
    pub fn parse_wtf8(text: &Wtf8) -> Result<Self, JsonError> {
        parse::normalize(text).map(Self)
    }

    /// `json.loads(bytes)`. The bytes are in UTF-8, UTF-16 or UTF-32.
    ///
    /// # Errors
    ///
    /// If Python cannot read the bytes.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, JsonError> {
        Self::parse_wtf8(&bytes::decode(bytes).ok_or(JsonError::NotText)?)
    }

    /// `json.dumps(self)`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_null(&self) -> bool {
        self.0 == "null"
    }

    /// The name of the type in Python, if a set or a `dict` cannot have the value as a key.
    #[must_use]
    pub fn unhashable(&self) -> Option<&'static str> {
        match self.0.as_bytes() {
            [b'[', ..] => Some("list"),
            [b'{', ..] => Some("dict"),
            _ => None,
        }
    }

    /// The value of a whole number, if it fits.
    #[must_use]
    pub fn to_i64(&self) -> Option<i64> {
        self.0.parse().ok()
    }

    /// The value of a number that is a `float` in Python. A whole number is none.
    #[must_use]
    pub fn to_f64(&self) -> Option<f64> {
        let is_whole = self
            .0
            .bytes()
            .all(|byte| matches!(byte, b'-' | b'0'..=b'9'));
        if is_whole { None } else { self.0.parse().ok() }
    }

    /// The value of a string.
    #[must_use]
    pub fn to_text(&self) -> Option<Wtf8Buf> {
        let escaped = self.0.strip_prefix('"')?.strip_suffix('"')?;
        if escaped.contains('\\') {
            return Some(Wtf8Buf::from_wide(&parse::units(escaped)));
        }
        Some(escaped.into())
    }

    /// The items of an array.
    #[must_use]
    pub fn to_items(&self) -> Option<Vec<Self>> {
        let items = self.0.strip_prefix('[')?.strip_suffix(']')?;
        Some(
            parse::split(items, ", ")
                .map(|item| Self(item.to_owned()))
                .collect(),
        )
    }

    /// The members of an object.
    #[must_use]
    pub fn to_object(&self) -> Option<JsonObject> {
        let members = self.0.strip_prefix('{')?.strip_suffix('}')?;
        let member = |member| {
            let mut parts = parse::split(member, ": ").map(|part| Self(part.to_owned()));
            Some((parts.next()?.to_text()?, parts.next()?))
        };
        parse::split(members, ", ").map(member).collect()
    }

    /// The value of this name, if this is an object that has it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Self> {
        self.to_object()?.get(name).cloned()
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<bool> for Json {
    fn from(is_true: bool) -> Self {
        Self(is_true.to_string())
    }
}

impl From<i64> for Json {
    fn from(number: i64) -> Self {
        Self(number.to_string())
    }
}

impl From<f64> for Json {
    fn from(number: f64) -> Self {
        Self(write::float(number))
    }
}

impl From<&Wtf8> for Json {
    fn from(text: &Wtf8) -> Self {
        let mut json = String::with_capacity(text.len() + 2);
        json.push('"');
        let start = write::push_plain(&mut json, text);
        for unit in text[start..].encode_wide() {
            write::push_unit(&mut json, unit);
        }
        json.push('"');
        Self(json)
    }
}

impl From<&str> for Json {
    fn from(text: &str) -> Self {
        Self::from(Wtf8::new(text))
    }
}

/// An array.
impl<J: Borrow<Json>> FromIterator<J> for Json {
    fn from_iter<I: IntoIterator<Item = J>>(items: I) -> Self {
        let mut json = "[".to_owned();
        for (place, item) in items.into_iter().enumerate() {
            json.push_str(if place == 0 { "" } else { ", " });
            json.push_str(item.borrow().as_str());
        }
        json.push(']');
        Self(json)
    }
}

impl From<&JsonObject> for Json {
    fn from(object: &JsonObject) -> Self {
        let members: Vec<_> = object
            .iter()
            .map(|(name, value)| format!("{}: {value}", Self::from(name)))
            .collect();
        Self(format!("{{{}}}", members.join(", ")))
    }
}

/// For JSON that a Rust program made or read itself.
impl From<serde_json::Value> for Json {
    fn from(value: serde_json::Value) -> Self {
        use serde_json::Value;
        match value {
            Value::Null => Self("null".to_owned()),
            Value::Bool(is_true) => is_true.into(),
            Value::Number(number) => match number.as_f64() {
                Some(float) if number.is_f64() => float.into(),
                _ => Self(number.to_string()),
            },
            Value::String(text) => text.as_str().into(),
            Value::Array(items) => items.into_iter().map(Self::from).collect(),
            Value::Object(members) => (&JsonObject::from(members)).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The expected texts come from `json.dumps(json.loads(text))` of Python 3.14.
    #[test]
    fn a_text_is_read_and_written_as_in_python() {
        for (text, expected) in [
            (" [1 ,2,\t{ \"a\" :null}]\r\n", r#"[1, 2, {"a": null}]"#),
            ("[]", "[]"),
            ("{ }", "{}"),
            ("[[], {}, [{}]]", "[[], {}, [{}]]"),
            (
                "[-0, -0.0, 1E5, 1.50, 0.00001, 1e16]",
                "[0, -0.0, 100000.0, 1.5, 1e-05, 1e+16]",
            ),
            (
                "[123456789012345678901234567890]",
                "[123456789012345678901234567890]",
            ),
            (
                "[NaN, Infinity, -Infinity, 1e999]",
                "[NaN, Infinity, -Infinity, Infinity]",
            ),
            (
                r#""\/\"\\\b\f\n\r\t\u00E9é😀\u007f""#,
                r#""/\"\\\b\f\n\r\t\u00e9\u00e9\ud83d\ude00\u007f""#,
            ),
            (r#"["\ud800b", "\uDC00"]"#, r#"["\ud800b", "\udc00"]"#),
            (
                r#"{"a": 1, "b": [2], "a": {"c": 3}}"#,
                r#"{"a": {"c": 3}, "b": [2]}"#,
            ),
            (r#"{"\u0061": 1, "a": 2, "a": 3}"#, r#"{"a": 3}"#),
        ] {
            assert_eq!(Json::parse(text).unwrap().as_str(), expected, "{text}");
            assert_eq!(Json::parse(expected).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn what_python_refuses_is_refused() {
        for text in [
            "",
            " ",
            "[1,]",
            "[1 2]",
            "[",
            "]",
            "{",
            r#"{"a"}"#,
            r#"{"a": 1,}"#,
            "{1: 2}",
            "[1}",
            "01",
            "1.",
            ".5",
            "+1",
            "-",
            "1e",
            "nan",
            "tru",
            "nullx",
            "1 2",
            "\"a",
            "\"\n\"",
            r#""\x""#,
            r#""\u12g4""#,
            r#""\u+123""#,
            r#""\ud8"#,
            "\u{feff}[1]",
            "\u{a0}1",
            "'a'",
        ] {
            let error = Json::parse(text).unwrap_err();
            assert!(matches!(error, JsonError::Syntax { .. }), "{text}");
        }
    }

    #[test]
    fn a_whole_number_can_have_4300_digits() {
        let digits = "1".repeat(4300);
        for text in [digits.clone(), format!("-{digits}")] {
            assert_eq!(Json::parse(&text).unwrap().as_str(), text);
        }
        let error = |text: String| Json::parse(&text).unwrap_err();
        for suffix in [".", ".e1", "e", "E+", "e-"] {
            assert!(matches!(
                error(format!("{digits}{suffix}")),
                JsonError::Syntax { .. }
            ));
            assert_eq!(
                error(format!("-{digits}1{suffix}")),
                JsonError::TooManyDigits(4301)
            );
        }
        assert!(matches!(
            error(format!("{digits}1.0e+")),
            JsonError::Syntax { .. }
        ));
        assert_eq!(
            Json::parse(&format!("{digits}1E+1")).unwrap().as_str(),
            "Infinity"
        );
        let too_long = error(format!("[{digits}1"));
        assert_eq!(too_long, JsonError::TooManyDigits(4301));
        assert_eq!(
            too_long.to_string(),
            "Exceeds the limit (4300 digits) for integer string conversion: value has 4301 digits; use \
             sys.set_int_max_str_digits() to increase the limit"
        );
        assert_eq!(
            Json::parse(&format!("{digits}1.0")).unwrap().as_str(),
            "Infinity"
        );
    }

    #[test]
    fn deep_json_needs_no_deep_stack() {
        let text = "[{\"a\": ".repeat(100_000) + "1" + &"}]".repeat(100_000);
        let json = Json::parse(&text).unwrap();
        assert_eq!(json.as_str(), text);
        assert_eq!(json.clone().to_items().unwrap().len(), 1);
    }

    #[test]
    fn the_parts_of_a_value_can_be_read() {
        let json = Json::parse(r#"{"a, b": ["x, y", {"c": "]"}], "\ud800": "\ud800", "n": null}"#)
            .unwrap();
        let object = json.to_object().unwrap();
        assert_eq!(Json::from(&object), json);
        assert_eq!(json.get("a, b").unwrap().to_items().unwrap().len(), 2);
        assert!(json.get("n").unwrap().is_null());
        assert_eq!(json.get("missing"), None);
        let half = Wtf8Buf::from_wide(&[0xD800]);
        assert_eq!(object.iter().nth(1), Some((&*half, &Json::from(&*half))));
        assert_eq!(json.to_text(), None);
        assert_eq!(json.to_items(), None);
        assert_eq!(Json::from("[1]").to_items(), None);
        assert_eq!(Json::parse("[]").unwrap().to_items(), Some(Vec::new()));
        assert_eq!(
            Json::parse("{}").unwrap().to_object(),
            Some(JsonObject::default())
        );
    }

    #[test]
    fn a_number_has_the_type_of_python() {
        let numbers = |text| {
            let json = Json::parse(text).unwrap();
            (json.to_i64(), json.to_f64())
        };
        assert_eq!(numbers("-9223372036854775808"), (Some(i64::MIN), None));
        assert_eq!(numbers("9223372036854775808"), (None, None));
        assert_eq!(numbers("1e2"), (None, Some(100.0)));
        assert_eq!(numbers("-Infinity"), (None, Some(f64::NEG_INFINITY)));
        assert!(numbers("NaN").1.is_some_and(f64::is_nan));
        for text in ["true", "null", r#""1""#, "[1]"] {
            assert_eq!(numbers(text), (None, None));
        }
    }

    #[test]
    fn a_value_of_serde_json_is_written_as_in_python() {
        let value = json!({
            "b": [1, true, null, "a\"\\/\n\u{1}\u{7f}é😀"], "a": {}, "c": [],
            "d": [0.5, 1.0, 1e16, 1.5e-5, 123_456.789, 0.0001, -0.0, 1_798_040_474.654_014, u64::MAX, i64::MIN],
        });
        assert_eq!(
            Json::from(value).as_str(),
            r#"{"b": [1, true, null, "a\"\\/\n\u0001\u007f\u00e9\ud83d\ude00"], "a": {}, "c": [], "d": [0.5, 1.0, 1e+16, 1.5e-05, 123456.789, 0.0001, -0.0, 1798040474.654014, 18446744073709551615, -9223372036854775808]}"#
        );
    }
}
