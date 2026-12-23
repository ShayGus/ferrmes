//! Text as Python handles it.
//!
//! JSON is written as `json.dumps` does it. Hermes makes names and check sums from this text, so another program must
//! write each byte in the same way. Python also has its own idea of white space.

use std::{io, sync::LazyLock};

use regex::Regex;
use serde::{Serialize, de::IgnoredAny};
use serde_json::{
    Value,
    ser::{Formatter, PrettyFormatter, Serializer},
};

/// Writes `json.dumps(value, indent=2, ensure_ascii=False)`, the form of most files of Hermes.
pub(super) fn write_pretty_json(to: impl io::Write, value: &impl Serialize) -> io::Result<()> {
    Ok(value.serialize(&mut Serializer::with_formatter(
        to,
        Pretty(PrettyFormatter::new()),
    ))?)
}

struct Pretty(PrettyFormatter<'static>);

/// Gives the parts of a list or of an object to the formatter of `serde_json`.
macro_rules! as_in_serde_json {
    ($($name:ident($($is_first:ident)?)),*) => {$(
        fn $name<W: ?Sized + io::Write>(&mut self, to: &mut W $(, $is_first: bool)?) -> io::Result<()> {
            self.0.$name(to $(, $is_first)?)
        }
    )*};
}

impl Formatter for Pretty {
    as_in_serde_json!(
        begin_array(),
        end_array(),
        begin_array_value(is_first),
        end_array_value(),
        begin_object(),
        end_object(),
        begin_object_key(is_first),
        begin_object_value(),
        end_object_value()
    );

    fn write_f64<W: ?Sized + io::Write>(&mut self, to: &mut W, number: f64) -> io::Result<()> {
        Python.write_f64(to, number)
    }
}

/// The text of `json.dumps(value)`.
pub(super) fn json_dumps(value: &impl Serialize) -> serde_json::Result<String> {
    let mut text = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut text, Python))?;
    String::from_utf8(text).map_err(serde::ser::Error::custom)
}

struct Python;

impl Formatter for Python {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { b", " })
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { b", " })
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, to: &mut W) -> io::Result<()> {
        to.write_all(b": ")
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, to: &mut W, number: f64) -> io::Result<()> {
        to.write_all(float_text(number).as_bytes())
    }

    fn write_string_fragment<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        text: &str,
    ) -> io::Result<()> {
        for letter in text.chars() {
            if matches!(letter, ' '..='~') {
                write!(to, "{letter}")?;
            } else {
                for half in letter.encode_utf16(&mut [0; 2]) {
                    write!(to, "\\u{half:04x}")?;
                }
            }
        }
        Ok(())
    }
}

/// The number as Python writes it: `1e-05` and `1e+16`, where Rust writes `1e-5` and `1e16`.
pub(super) fn float_text(number: f64) -> String {
    let text = format!("{number:e}");
    let Some((digits, exponent)) = text.split_once('e') else {
        return text;
    };
    match exponent.parse::<i32>() {
        Ok(-4..16) => format!("{number:?}"),
        Ok(exponent) => format!(
            "{digits}e{sign}{size:02}",
            sign = if exponent < 0 { '-' } else { '+' },
            size = exponent.abs()
        ),
        // Not a number, or without end. JSON has no such numbers.
        Err(_) => text,
    }
}

/// A value that Rust cannot hold or write, so Python must do the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OnlyPython;

/// Why [`parse`] has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoValue {
    /// It is not JSON for Python either.
    Broken,
    /// Python can read it, but Rust cannot hold it, for example half of a surrogate pair or `NaN`.
    OnlyPython,
}

/// `json.loads` for the text of a file. It tells a broken text from one that only Python can read. So nobody replaces
/// good data because it looks broken.
pub(super) fn parse(text: &str) -> Result<Value, NoValue> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|_| {
        let is_json = serde_json::from_str::<IgnoredAny>(text).is_ok();
        if is_json || text.contains("NaN") || text.contains("Infinity") {
            NoValue::OnlyPython
        } else {
            NoValue::Broken
        }
    })
}

/// White space for `str.strip` and `str.split`. Unlike Rust, Python counts the four separators of ASCII too.
pub(super) fn is_space(letter: char) -> bool {
    letter.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&letter)
}

/// `str.strip()`.
pub(super) fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `str.split()`.
#[allow(dead_code, reason = "a new part of the port takes it when it needs it")]
pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}

/// The first `count` letters, as `text[:count]`.
pub(super) fn first_letters(text: &str, count: usize) -> &str {
    let end = text.char_indices().nth(count);
    end.map_or(text, |(end, _)| &text[..end])
}

/// `repr(text)`, which `%r` in a log line writes.
pub(super) fn quoted(text: &str) -> String {
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{C}\p{Z}]"));
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let shown = |letter: char| match letter {
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        '\\' => "\\\\".to_owned(),
        _ if letter == quote => format!("\\{letter}"),
        ' '..='~' => letter.into(),
        _ if !HIDDEN.is_match(letter.encode_utf8(&mut [0; 4])) => letter.into(),
        _ => match u32::from(letter) {
            number @ ..=0xff => format!("\\x{number:02x}"),
            number @ ..=0xffff => format!("\\u{number:04x}"),
            number => format!("\\U{number:08x}"),
        },
    };
    let text: String = text.chars().map(shown).collect();
    format!("{quote}{text}{quote}")
}

/// `repr(value)`. `None` is a value that JSON does not have, except a tuple.
pub(super) fn repr(value: &Value) -> Option<String> {
    let all = |items: &[Value]| {
        let items: Option<Vec<_>> = items.iter().map(repr).collect();
        items.map(|items| items.join(", "))
    };
    Some(match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => match number.as_f64() {
            Some(number_with_point) if number.is_f64() => float_text(number_with_point),
            _ => number.to_string(),
        },
        Value::String(text) => quoted(text),
        Value::Array(items) => format!("[{}]", all(items)?),
        Value::Object(content) => match content.iter().next() {
            Some((tag, Value::Array(items))) if tag == "$tuple" => match items.as_slice() {
                [one] => format!("({},)", repr(one)?),
                items => format!("({})", all(items)?),
            },
            Some((tag, Value::String(number))) if tag == "$float" => number.clone(),
            Some((tag, _)) if tag.starts_with('$') => return None,
            _ => {
                let row = |(key, value): (&String, &Value)| {
                    Some(format!("{}: {}", quoted(key), repr(value)?))
                };
                let rows: Option<Vec<_>> = content.iter().map(row).collect();
                format!("{{{}}}", rows?.join(", "))
            }
        },
    })
}

/// `float(value)`. `None` is a value that Python refuses too.
pub(super) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let text = strip(text);
            let is_split_well = !text.starts_with('_') && !text.ends_with('_');
            let is_digit =
                |letter: Option<char>| letter.is_some_and(|letter| letter.is_ascii_digit());
            // `1_000` is a number for Python, but `1__0` and `1_.5` are not.
            let is_between_digits = text.match_indices('_').all(|(at, _)| {
                is_digit(text[..at].chars().next_back()) && is_digit(text[at + 1..].chars().next())
            });
            let number = text.replace('_', "").parse().ok();
            number.filter(|_| is_split_well && is_between_digits)
        }
        _ => None,
    }
}

/// `int(value)`. `None` is a value that Python refuses too, or a number that is too large for Rust.
pub(super) fn whole_number(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(value) => Some(i64::from(*value)),
        Value::Number(number) => number.as_i64().or_else(|| {
            let number = number.as_f64()?.trunc();
            // The text of a whole number has no point, so Rust can read it back without a loss.
            format!("{number:.0}").parse().ok()
        }),
        Value::String(text) => {
            let text = strip(text);
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            let is_split_well = digits
                .split('_')
                .all(|part| !part.is_empty() && part.chars().all(|digit| digit.is_ascii_digit()));
            let number = text.replace('_', "").parse().ok();
            number.filter(|_| is_split_well)
        }
        _ => None,
    }
}

/// The name of the class of a value, as `type(value).__name__`.
pub(super) fn class_name(value: &Value) -> &str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(content) => match content.keys().next().map(String::as_str) {
            Some("$float") => "float",
            Some("$tuple") => "tuple",
            Some("$set") => "set",
            Some("$time") => "datetime",
            Some("$path") => "PosixPath",
            _ => "dict",
        },
    }
}

/// `parse_bool` for a text of the settings. Another word gives the `default`.
pub(super) fn yes_or_no(text: &str, default: bool) -> bool {
    match strip(text).to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

/// Makes a pattern of this program ready. `\d`, `\s` and `\w` mean all letters of Unicode, as in Python.
#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
pub(super) fn pattern(text: &'static str) -> Regex {
    Regex::new(text).expect("a pattern of this program is right")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The texts come from `json.dumps` with the same values.
    #[test]
    fn json_is_written_as_in_python() {
        let value = json!({
            "b": [1, true, null, "a\"\\/\n\u{1}\u{7f}é😀"], "a": {}, "c": [],
            "d": [0.5, 1.0, 1e16, 1.5e-5, 123_456.789, 0.0001, -0.0, 1_798_040_474.654_014],
        });
        assert_eq!(
            json_dumps(&value).unwrap(),
            r#"{"b": [1, true, null, "a\"\\/\n\u0001\u007f\u00e9\ud83d\ude00"], "a": {}, "c": [], "d": [0.5, 1.0, 1e+16, 1.5e-05, 123456.789, 0.0001, -0.0, 1798040474.654014]}"#
        );
    }

    /// The texts come from `repr` with the same values.
    #[test]
    fn a_log_line_shows_a_value_as_in_python() {
        let value = json!([
            "a'b", "a'\"b", "\t\u{1}\u{7f}\u{a0}\u{200b}\u{e000}é😀\\", null, true, 1, 2.0, {"k": ["v"]},
            {"$tuple": ["", "discord"]}, {"$tuple": [1]},
        ]);
        assert_eq!(
            repr(&value).unwrap(),
            r#"["a'b", 'a\'"b', '\t\x01\x7f\xa0\u200b\ue000é😀\\', None, True, 1, 2.0, {'k': ['v']}, ('', 'discord'), (1,)]"#
        );
        assert_eq!(repr(&json!({"$ref": 7})), None);
    }

    #[test]
    fn a_whole_number_can_be_a_text() {
        for (text, number) in [(" 12 ", 12), ("-1_000", -1000), ("+5", 5), ("007", 7)] {
            assert_eq!(whole_number(&json!(text)), Some(number), "{text}");
        }
        for text in ["", "-", "1.5", "1__0", "_1", "0x10", "+-5", "1e3", "one"] {
            assert_eq!(whole_number(&json!(text)), None, "{text}");
        }
        assert_eq!(whole_number(&json!(-2.9)), Some(-2));
        assert_eq!(whole_number(&json!(1e300)), None);
        assert_eq!(whole_number(&json!(true)), Some(1));
        assert_eq!(whole_number(&json!(null)), None);
    }

    #[test]
    fn a_text_is_a_number_when_python_takes_it() {
        let numbers = [" 4 ", "1_000", "+.5", "1e3"].map(|text| number(&text.into()));
        assert_eq!(numbers, [4.0, 1000.0, 0.5, 1000.0].map(Some));
        assert_eq!(number(&true.into()), Some(1.0));
        for text in ["", "1__0", "_1", "1_.5", "0x1", "four"] {
            assert_eq!(number(&text.into()), None, "{text}");
        }
    }
}
