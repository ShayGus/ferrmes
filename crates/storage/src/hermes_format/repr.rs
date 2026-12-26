//! `repr()` of Python. Hermes makes the display identity of a message from it.

pub use ferrmes_types::str_repr;
pub(crate) use ferrmes_types::{bytes_repr, float_repr};

use ferrmes_types::{Json, Wtf8};
use rusqlite::types::ValueRef;

pub(crate) fn str_or_none_repr<T: AsRef<Wtf8> + ?Sized>(text: Option<&T>) -> String {
    text.map_or_else(|| "None".to_owned(), str_repr)
}

/// `repr` of the value of a cell.
pub(crate) fn cell_repr(cell: ValueRef<'_>) -> String {
    match cell {
        ValueRef::Null => "None".to_owned(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Real(number) => float_repr(number),
        ValueRef::Text(text) => str_repr(&*String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => bytes_repr(bytes),
    }
}

/// `repr(json.loads(json))`. The text of the JSON has the same commas and colons, so only words and strings change. It can
/// have thousands of levels, so this does not go into them.
pub(crate) fn json_repr(json: &Json) -> String {
    const WORDS: [(&str, &str); 6] = [
        ("null", "None"),
        ("true", "True"),
        ("false", "False"),
        ("NaN", "nan"),
        ("-Infinity", "-inf"),
        ("Infinity", "inf"),
    ];
    let mut rest = json.as_str();
    let mut repr = String::with_capacity(rest.len());
    while let Some(ch) = rest.chars().next() {
        let length = if ch == '"' {
            let length = string_length(rest);
            let text = Json::parse(&rest[..length])
                .ok()
                .and_then(|text| text.to_text());
            repr.push_str(&str_repr(&text.unwrap_or_default()));
            length
        } else if let Some((word, value)) = WORDS.iter().find(|(word, _)| rest.starts_with(word)) {
            repr.push_str(value);
            word.len()
        } else {
            repr.push(ch);
            ch.len_utf8()
        };
        rest = &rest[length..];
    }
    repr
}

/// The length of the string at the start, with its quotes.
fn string_length(json: &str) -> usize {
    let mut bytes = json.bytes().enumerate().skip(1);
    while let Some((place, byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'"' => return place + 1,
            _ => {}
        }
    }
    json.len()
}

/// `repr` of a tuple: `(1,)` and `(1, 2)`.
pub(crate) fn tuple_repr(items: &[String]) -> String {
    match items {
        [only] => format!("({only},)"),
        _ => format!("({})", items.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts come from Python 3.14.
    #[test]
    fn json_has_the_repr_of_python() {
        for (json, repr) in [
            (
                "[null, true, false, NaN, -Infinity, Infinity, -1, 1.5e+300]",
                "[None, True, False, nan, -inf, inf, -1, 1.5e+300]",
            ),
            (
                r#"{"a": "it's \"x\"", "[": [], "": {}}"#,
                r#"{'a': 'it\'s "x"', '[': [], '': {}}"#,
            ),
            (
                r#"{"n\n\u00e9\ud83d": "null, true: \\"}"#,
                r"{'n\né\ud83d': 'null, true: \\'}",
            ),
        ] {
            let json = Json::parse(json).unwrap();
            assert_eq!(json_repr(&json), repr);
        }
    }
}
