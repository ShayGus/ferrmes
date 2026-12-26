use std::{
    fmt,
    num::{IntErrorKind, ParseIntError},
};

use chrono::{Datelike, NaiveDate};
use ferrmes_types::{float_repr, str_repr};
use serde_json::Value;

use crate::Timestamp;

/// A value of a YAML text. It prints as `repr` of Python does.
#[derive(Clone, Debug, PartialEq)]
pub enum Yaml {
    Null,
    Bool(bool),
    /// The decimal digits, because Python has no limit for a whole number.
    Integer(String),
    Float(f64),
    Text(String),
    Date(NaiveDate),
    Time(Timestamp),
    List(Vec<Self>),
    Map(Vec<(Self, Self)>),
    /// The place where a list holds itself. Python prints `[...]`.
    ListAgain,
    /// The place where a map holds itself. Python prints `{...}`.
    MapAgain,
}

impl Yaml {
    /// The value of a text key of a map.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Self> {
        let Self::Map(pairs) = self else { return None };
        let is_name = |key: &Self| matches!(key, Self::Text(text) if text == name);
        pairs
            .iter()
            .find(|(key, _)| is_name(key))
            .map(|(_, value)| value)
    }

    /// `str(value)`.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Date(date) => date.to_string(),
            Self::Time(time) => time.to_string(),
            other => other.to_string(),
        }
    }

    /// `float(value)`, or nothing if Python raises an error.
    #[must_use]
    pub fn to_float(&self) -> Option<f64> {
        match self {
            Self::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
            Self::Float(number) => Some(*number),
            Self::Integer(text) | Self::Text(text) => plain_digits(text)?.parse().ok(),
            _ => None,
        }
    }

    /// `int(value)`, or nothing if Python raises an error. A number outside the limits of the result becomes the limit.
    #[must_use]
    pub fn to_integer(&self) -> Option<i64> {
        let digits = match self {
            Self::Bool(is_one) => return Some(i64::from(*is_one)),
            Self::Float(number) if number.is_finite() => format!("{:.0}", number.trunc()),
            Self::Integer(text) | Self::Text(text) => plain_digits(text)?,
            _ => return None,
        };
        digits.parse().map_or_else(
            |error: ParseIntError| match error.kind() {
                IntErrorKind::PosOverflow => Some(i64::MAX),
                IntErrorKind::NegOverflow => Some(i64::MIN),
                _ => None,
            },
            Some,
        )
    }

    /// The value for a part of ferrmes that reads JSON. What JSON does not have becomes the text of `str(value)`: a
    /// date, a number that is not finite, and a whole number with more than 64 bits. A key becomes `str(key)`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(value) => Value::Bool(*value),
            Self::Integer(digits) => match (digits.parse::<i64>(), digits.parse::<u64>()) {
                (Ok(number), _) => number.into(),
                (_, Ok(number)) => number.into(),
                _ => digits.as_str().into(),
            },
            Self::Float(number) if number.is_finite() => (*number).into(),
            Self::List(items) => items.iter().map(Self::to_json).collect(),
            Self::Map(pairs) => {
                let pairs = pairs
                    .iter()
                    .map(|(key, value)| (key.key_text(), value.to_json()));
                Value::Object(pairs.collect())
            }
            other => other.to_text().into(),
        }
    }

    /// `str(key)`. A list that is a key is a tuple.
    fn key_text(&self) -> String {
        match self {
            Self::List(_) => self.key_repr(),
            other => other.to_text(),
        }
    }

    fn key_repr(&self) -> String {
        match self {
            Self::List(items) => match items.as_slice() {
                [only] => format!("({only},)"),
                items => format!("({})", joined(items)),
            },
            other => other.to_string(),
        }
    }
}

/// The text of a number without the space around it and without the `_` that Python allows between two digits.
fn plain_digits(text: &str) -> Option<String> {
    let text = text.trim();
    let ends_with_digit = |part: &str| part.ends_with(|ch: char| ch.is_ascii_digit());
    let starts_with_digit = |part: &str| part.starts_with(|ch: char| ch.is_ascii_digit());
    let parts: Vec<_> = text.split('_').collect();
    let is_right = parts
        .windows(2)
        .all(|pair| ends_with_digit(pair[0]) && starts_with_digit(pair[1]));
    is_right.then(|| parts.concat())
}

fn joined(items: &[Yaml]) -> String {
    let items: Vec<_> = items.iter().map(Yaml::to_string).collect();
    items.join(", ")
}

impl fmt::Display for Yaml {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("None"),
            Self::Bool(true) => f.write_str("True"),
            Self::Bool(false) => f.write_str("False"),
            Self::Integer(digits) => f.write_str(digits),
            Self::Float(number) => f.write_str(&float_repr(*number)),
            Self::Text(text) => f.write_str(&str_repr(text.as_str())),
            Self::Date(date) => write!(
                f,
                "datetime.date({}, {}, {})",
                date.year(),
                date.month(),
                date.day()
            ),
            Self::Time(time) => time.write_repr(f),
            Self::List(items) => write!(f, "[{}]", joined(items)),
            Self::Map(pairs) => {
                let pairs = pairs
                    .iter()
                    .map(|(key, value)| format!("{}: {value}", key.key_repr()));
                write!(f, "{{{}}}", pairs.collect::<Vec<_>>().join(", "))
            }
            Self::ListAgain => f.write_str("[...]"),
            Self::MapAgain => f.write_str("{...}"),
        }
    }
}
