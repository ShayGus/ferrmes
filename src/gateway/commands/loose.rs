//! Values as Python reads them where Hermes does not check their type.

use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

use super::command::whole_number;
use crate::gateway::{
    python::{known_repr, strip},
    rules::values::{self, Set, Tuple, is_true},
};

/// The text of `str(value or "")`.
pub(in crate::gateway) fn text(value: &Value) -> String {
    if is_true(value) {
        to_text(value)
    } else {
        String::new()
    }
}

/// The text of `str(value)`. For a list with an object of Python in it, Rust does not know the text and gives the JSON.
pub(in crate::gateway) fn to_text(value: &Value) -> String {
    let text = values::to_text(value).or_else(|| known_repr(value));
    text.unwrap_or_else(|| value.to_string())
}

/// The value itself, and for a member of an enumeration its value. In Python a `StrEnum` member is equal to its text.
pub(in crate::gateway) fn plain(value: &Value) -> &Value {
    match value.get("$enum") {
        Some(_) => &value["v"],
        None => value,
    }
}

/// Whether it is a text of Python, also one that Rust cannot hold.
pub(in crate::gateway) fn is_text(value: &Value) -> bool {
    value.is_string() || value.get("$codes").is_some()
}

/// A number with a point, also `inf` and `nan`, which JSON does not have.
pub(in crate::gateway) struct Float(pub f64);

impl<'de> Deserialize<'de> for Float {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(from)?;
        let number = match value.get("$float") {
            Some(word) => word.as_str().and_then(|word| word.parse().ok()),
            None => value.as_f64(),
        };
        let number = number.ok_or_else(|| D::Error::custom(format!("{value} is no number")))?;
        Ok(Self(number))
    }
}

/// A text without the space around it. Another kind of value is an empty text.
pub(in crate::gateway) fn clean(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(String::new, |text| strip(text).to_owned())
}

/// The number of `int(value)`, or 0 where Python has none.
pub(in crate::gateway) fn whole(value: &Value) -> i64 {
    match value {
        Value::Bool(is_one) => i64::from(*is_one),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Python cuts the number in the same way"
        )]
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|number| number as i64))
            .unwrap_or_default(),
        Value::String(text) => whole_number(text).unwrap_or_default(),
        _ => 0,
    }
}

/// A number with a comma after each three digits, as `f"{number:,}"` writes it.
pub(in crate::gateway) fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::new();
    if number < 0 {
        text.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A field that is a text or `None`. Some tests and old files have a number there.
pub(in crate::gateway) fn optional_text<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Null => None,
        Value::String(text) => Some(text),
        value => Some(value.to_string()),
    })
}

/// A field that counts as `true` or as `false`.
pub(in crate::gateway) fn truth<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Value::deserialize(from).map(|value| is_true(&value))
}

/// The pairs of a plain dictionary. Another kind of value has none.
pub(in crate::gateway) fn dict(value: &Value) -> Option<&Map<String, Value>> {
    let has_tag = |pairs: &Map<_, _>| {
        pairs
            .keys()
            .next()
            .is_some_and(|key: &String| key.starts_with('$'))
    };
    value.as_object().filter(|pairs| !has_tag(pairs))
}

/// The members of a list, a tuple or a set, where it does not matter which one it is.
#[derive(Deserialize)]
#[serde(untagged)]
pub(in crate::gateway) enum Items<T> {
    List(Vec<T>),
    Tuple(Tuple<Vec<T>>),
    Set(Set<T>),
}

impl<T> Items<T> {
    pub(in crate::gateway) fn into_vec(self) -> Vec<T> {
        match self {
            Self::List(items) | Self::Tuple(Tuple { items }) | Self::Set(Set { items, .. }) => {
                items
            }
        }
    }
}

/// The pairs of a dictionary, in their order. The keys can be any value.
#[derive(Deserialize)]
#[serde(untagged)]
pub(in crate::gateway) enum Pairs<K, V> {
    Any(AnyKeys<K, V>),
    /// Without a pair it has the form of a plain JSON object.
    Empty(Nothing),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct AnyKeys<K, V> {
    #[serde(rename = "$map")]
    pairs: Vec<(K, V)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Nothing {}

impl<K, V> Pairs<K, V> {
    pub(in crate::gateway) fn into_vec(self) -> Vec<(K, V)> {
        match self {
            Self::Any(AnyKeys { pairs }) => pairs,
            Self::Empty(Nothing {}) => Vec::new(),
        }
    }
}

/// The lines of `str.splitlines()`. Python ends a line at more signs than Rust.
pub(in crate::gateway) fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let is_end = |letter| matches!(letter, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
        let Some((line, after)) = rest.split_once(is_end) else {
            lines.push(rest);
            break;
        };
        lines.push(line);
        let is_pair = rest[line.len()..].starts_with("\r\n");
        rest = if is_pair { &after[1..] } else { after };
    }
    lines
}

/// Whether the value of a field `platform` means a client of this computer, such as the terminal, and no chat app.
pub(in crate::gateway) fn is_local(app: &Value) -> bool {
    app["$enum"] == "gateway.config:Platform" && app["v"] == "local"
}

#[cfg(test)]
mod tests {
    use super::{grouped, split_lines};

    #[test]
    fn a_number_has_commas() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (-1_234_567, "-1,234,567"),
        ] {
            assert_eq!(grouped(number), text);
        }
    }

    #[test]
    fn lines_end_as_in_python() {
        assert_eq!(split_lines(""), [""; 0]);
        assert_eq!(split_lines("a"), ["a"]);
        let text = "a\n\nb\r\nc\rd\u{b}e\u{2028}f\n";
        assert_eq!(split_lines(text), ["a", "", "b", "c", "d", "e", "f"]);
    }
}
