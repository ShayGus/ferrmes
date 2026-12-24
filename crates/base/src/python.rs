//! Text as Python handles it.
//!
//! JSON is written as `json.dumps` does it. Hermes makes names and check sums from this text, so another program must
//! write each byte in the same way. Python also has its own idea of white space, and its own
//! way to show a value.

use std::{fmt::Write as _, io, sync::LazyLock};

use regex::Regex;
use serde::{Serialize, de::IgnoredAny};
use serde_json::{
    Value,
    ser::{Formatter, PrettyFormatter, Serializer},
};

/// Writes `json.dumps(value, indent=2, ensure_ascii=False)`, the form of most files of Hermes.
pub fn write_pretty_json(to: impl io::Write, value: &impl Serialize) -> io::Result<()> {
    let layout = Pretty {
        lines: PrettyFormatter::new(),
        is_ascii: false,
    };
    Ok(value.serialize(&mut Serializer::with_formatter(to, layout))?)
}

/// The text of `json.dumps(value, indent=2)`.
pub fn json_dumps_pretty(value: &impl Serialize) -> serde_json::Result<String> {
    dumps(
        value,
        Pretty {
            lines: PrettyFormatter::new(),
            is_ascii: true,
        },
    )
}

struct Pretty {
    lines: PrettyFormatter<'static>,
    is_ascii: bool,
}

/// Gives the parts of a list or of an object to the formatter of `serde_json`.
macro_rules! as_in_serde_json {
    ($($name:ident($($is_first:ident)?)),*) => {$(
        fn $name<W: ?Sized + io::Write>(&mut self, to: &mut W $(, $is_first: bool)?) -> io::Result<()> {
            self.lines.$name(to $(, $is_first)?)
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
        to.write_all(float_text(number).as_bytes())
    }

    fn write_string_fragment<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        text: &str,
    ) -> io::Result<()> {
        write_text(to, text, self.is_ascii)
    }
}

/// The text of `json.dumps(value)`.
pub fn json_dumps(value: &impl Serialize) -> serde_json::Result<String> {
    dumps(value, ONE_LINE)
}

/// The text of `json.dumps(value, ensure_ascii=False)`.
pub fn json_dumps_utf8(value: &impl Serialize) -> serde_json::Result<String> {
    let layout = OneLine {
        is_ascii: false,
        ..ONE_LINE
    };
    dumps(value, layout)
}

/// The text of `json.dumps(value, separators=(",", ":"))`.
pub fn json_dumps_compact(value: &impl Serialize) -> serde_json::Result<String> {
    let layout = OneLine {
        comma: b",",
        colon: b":",
        is_ascii: true,
    };
    dumps(value, layout)
}

/// The bytes of `json.dumps(value, separators=(",", ":"), ensure_ascii=False)`.
pub fn json_compact_line(value: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    let layout = OneLine {
        comma: b",",
        colon: b":",
        is_ascii: false,
    };
    let mut line = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut line, layout))?;
    Ok(line)
}

/// Writes `json.dumps(value, ensure_ascii=False)`.
pub fn write_json_line(to: impl io::Write, value: &impl Serialize) -> io::Result<()> {
    let layout = OneLine {
        is_ascii: false,
        ..ONE_LINE
    };
    Ok(value.serialize(&mut Serializer::with_formatter(to, layout))?)
}

/// The number of bytes of `json.dumps(value, ensure_ascii=False)`.
pub fn json_line_length(value: &impl Serialize) -> Option<usize> {
    let mut line = Vec::new();
    write_json_line(&mut line, value).ok()?;
    Some(line.len())
}

fn dumps(value: &impl Serialize, layout: impl Formatter) -> serde_json::Result<String> {
    let mut text = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut text, layout))?;
    String::from_utf8(text).map_err(serde::ser::Error::custom)
}

/// Whether no number of the value was rounded. A large whole number becomes a `f64` in `serde_json`.
pub fn is_exact(value: &Value) -> bool {
    const FIRST_ROUNDED: f64 = 9_223_372_036_854_775_808.0;
    match value {
        Value::Array(items) => items.iter().all(is_exact),
        Value::Object(map) => map.values().all(is_exact),
        Value::Number(number) if number.is_f64() => number
            .as_f64()
            .is_some_and(|size| size.abs() < FIRST_ROUNDED),
        _ => true,
    }
}

/// The value with the names in each object in the order of `sort_keys=True`.
pub fn sorted(mut value: Value) -> Value {
    value.sort_all_objects();
    value
}

struct OneLine {
    comma: &'static [u8],
    colon: &'static [u8],
    is_ascii: bool,
}

const ONE_LINE: OneLine = OneLine {
    comma: b", ",
    colon: b": ",
    is_ascii: true,
};

impl Formatter for OneLine {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { self.comma })
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { self.comma })
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, to: &mut W) -> io::Result<()> {
        to.write_all(self.colon)
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, to: &mut W, number: f64) -> io::Result<()> {
        to.write_all(float_text(number).as_bytes())
    }

    fn write_string_fragment<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        text: &str,
    ) -> io::Result<()> {
        write_text(to, text, self.is_ascii)
    }
}

/// Writes a text. With `is_ascii`, each sign that is not plain ASCII becomes an escape.
fn write_text(to: &mut (impl io::Write + ?Sized), text: &str, is_ascii: bool) -> io::Result<()> {
    if !is_ascii {
        return to.write_all(text.as_bytes());
    }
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

/// The number as Python writes it: `1e-05` and `1e+16`, where Rust writes `1e-5` and `1e16`.
pub fn float_text(number: f64) -> String {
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

/// Whether `value` is true in an `if`. A tuple, a set, bytes and a dictionary with other keys come as an object with a
/// mark, and an empty one of them is not true.
pub fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => ["$tuple", "$set", "$map", "$bytes"]
            .iter()
            .find_map(|mark| map.get(*mark))
            .map_or(!map.is_empty(), is_true),
    }
}

/// The result of `a == b`. There, `1`, `1.0` and `True` are the same.
pub fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| equal(a, b)))
        }
        (Value::Number(_) | Value::Bool(_), Value::Number(_) | Value::Bool(_)) => {
            let whole = |value: &Value| value.as_i64().or_else(|| value.as_bool().map(i64::from));
            match (whole(a), whole(b)) {
                (Some(a), Some(b)) => a == b,
                (a_whole, b_whole) => {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "a whole number that is not exact is not compared with a whole one"
                    )]
                    let size = |value: &Value, whole: Option<i64>| {
                        whole.map(|whole| whole as f64).or_else(|| value.as_f64())
                    };
                    size(a, a_whole) == size(b, b_whole)
                }
            }
        }
        (a, b) => a == b,
    }
}

/// A value that Rust cannot hold or write, so Python must do the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlyPython;

/// Why [`parse`] has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoValue {
    /// It is not JSON for Python either.
    Broken,
    /// Python can read it, but Rust cannot hold it, for example half of a surrogate pair, `NaN` or a very large
    /// number.
    OnlyPython,
}

/// `json.loads` for the text of a file. It tells a broken text from one that only Python can read. So nobody replaces
/// good data because it looks broken.
pub fn parse(text: &str) -> Result<Value, NoValue> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let error = match serde_json::from_str(text) {
        Ok(value) if is_exact(&value) => return Ok(value),
        Ok(_) => return Err(NoValue::OnlyPython),
        Err(error) => error.to_string(),
    };
    let is_json = serde_json::from_str::<IgnoredAny>(text).is_ok();
    let is_too_deep = error.contains("recursion limit");
    if is_json || is_too_deep || text.contains("NaN") || text.contains("Infinity") {
        Err(NoValue::OnlyPython)
    } else {
        Err(NoValue::Broken)
    }
}

/// White space for `str.strip` and `str.split`. Unlike Rust, Python counts the four separators of ASCII too.
pub fn is_space(letter: char) -> bool {
    letter.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&letter)
}

/// `str.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `str.split()`.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}

/// The first `count` letters, as `text[:count]`.
pub fn first_letters(text: &str, count: usize) -> &str {
    let end = text.char_indices().nth(count);
    end.map_or(text, |(end, _)| &text[..end])
}

/// A text as one line of a log or of an answer: one space between the words, no hidden signs, and not longer than the
/// limit.
pub fn one_line(text: &str, limit: usize) -> String {
    let line = words(text).collect::<Vec<_>>().join(" ");
    line.chars()
        .filter(|letter| is_printable(*letter))
        .take(limit)
        .collect()
}

/// `str.title()`: each word begins with a big letter.
pub fn title(text: &str) -> String {
    let mut is_inside = false;
    let mut title = String::new();
    for letter in text.chars() {
        if is_inside {
            title.extend(letter.to_lowercase());
        } else {
            title.extend(letter.to_uppercase());
        }
        is_inside = letter.is_alphabetic();
    }
    title
}

/// The number of `int(text)`. `None` if it is no number, or if it needs more than 64 bits.
pub fn integer(text: &str) -> Option<i64> {
    let text = strip(text);
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let is_number = digits
        .split('_')
        .all(|part| !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit()));
    is_number.then(|| text.replace('_', "").parse().ok())?
}

/// The text of `str(value)`.
pub fn str_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        // A text with half of a surrogate pair, see `rules/halves.rs`.
        Value::Object(map) if let Some(Value::Array(codes)) = map.get("$codes") => {
            let codes = codes.iter().filter_map(Value::as_u64);
            let letters = codes.map(|code| u32::try_from(code).ok().and_then(char::from_u32));
            letters
                .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        other => repr(other),
    }
}

/// The text of `repr(value)`, as `%r` and `{value!r}` write it.
pub fn repr(value: &Value) -> String {
    let list = |items: Vec<String>| items.join(", ");
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => match number.as_f64() {
            Some(size) if number.is_f64() => float_text(size),
            _ => number.to_string(),
        },
        Value::String(text) => quoted(text),
        Value::Array(items) => format!("[{}]", list(items.iter().map(repr).collect())),
        Value::Object(map) => match map.iter().next() {
            Some((tag, Value::Array(items))) if tag == "$tuple" => match items.as_slice() {
                [one] => format!("({},)", repr(one)),
                items => format!("({})", list(items.iter().map(repr).collect())),
            },
            // Not a number, without end, or longer than 64 bits. JSON in Rust has no such numbers.
            Some((tag, Value::String(number))) if tag == "$float" || tag == "$int" => {
                number.clone()
            }
            _ => {
                let pairs = map
                    .iter()
                    .map(|(name, value)| format!("{}: {}", quoted(name), repr(value)));
                format!("{{{}}}", list(pairs.collect()))
            }
        },
    }
}

/// [`repr`] for a value that can have a Python object in it. Then Rust does not know the text.
pub fn known_repr(value: &Value) -> Option<String> {
    fn is_known(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().all(is_known),
            Value::Object(map) => {
                map.keys().all(|name| {
                    !name.starts_with('$') || matches!(name.as_str(), "$tuple" | "$float" | "$int")
                }) && map.values().all(is_known)
            }
            _ => true,
        }
    }
    is_known(value).then(|| repr(value))
}

/// `repr(text)`.
pub fn quoted(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut written = String::from(quote);
    for letter in text.chars() {
        match letter {
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            '\\' => written.push_str("\\\\"),
            _ if letter == quote => written.extend(['\\', letter]),
            _ if is_printable(letter) => written.push(letter),
            _ => {
                let number = u32::from(letter);
                // To write into a `String` cannot fail.
                match number {
                    ..=0xFF => write!(written, "\\x{number:02x}"),
                    0x100..=0xFFFF => write!(written, "\\u{number:04x}"),
                    _ => write!(written, "\\U{number:08x}"),
                }
                .ok();
            }
        }
    }
    written.push(quote);
    written
}

/// `repr(bytes)`.
pub fn quoted_bytes(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        b'"'
    } else {
        b'\''
    };
    let mut text = format!("b{}", char::from(quote));
    for byte in bytes {
        match byte {
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            b'\\' => text.push_str("\\\\"),
            _ if *byte == quote => text.extend(['\\', char::from(quote)]),
            b' '..=b'~' => text.push(char::from(*byte)),
            // To write into a `String` cannot fail.
            _ => write!(text, "\\x{byte:02x}").unwrap_or_default(),
        }
    }
    text.push(char::from(quote));
    text
}

/// `letter.isprintable()`.
pub fn is_printable(letter: char) -> bool {
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{C}\p{Z}&&[^ ]]"));
    letter.is_ascii_graphic() || !OTHERS.is_match(letter.encode_utf8(&mut [0; 4]))
}

/// `float(value)`. `None` is a value that Python refuses too.
pub fn number(value: &Value) -> Option<f64> {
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
pub fn whole_number(value: &Value) -> Option<i64> {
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
pub fn class_name(value: &Value) -> &str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(content) => match content.keys().next().map(String::as_str) {
            Some("$float") => "float",
            Some("$int") => "int",
            Some("$tuple") => "tuple",
            Some("$set") => "set",
            Some("$time") => "datetime",
            Some("$path") => "PosixPath",
            _ => "dict",
        },
    }
}

/// `parse_bool` for a text of the settings. Another word gives the `default`.
pub fn yes_or_no(text: &str, default: bool) -> bool {
    match strip(text).to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

/// Makes a pattern of this program ready. `\s` has four more letters in Python, and `\w` has no combining marks there.
/// `$` has the meaning of Rust. See `gateway/pattern.rs` for a pattern with all signs of Python.
#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
pub fn pattern(text: &'static str) -> Regex {
    let text = text
        .replace(r"\s", r"[\s\x1c-\x1f]")
        .replace(r"\S", r"[^\s\x1c-\x1f]")
        .replace(r"\w", r"[\p{L}\p{N}_]");
    Regex::new(&text).expect("a pattern of this program is right")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn bytes_are_shown_like_in_python() {
        assert_eq!(quoted_bytes(b"a\n\xe9"), r"b'a\n\xe9'");
        assert_eq!(quoted_bytes(b"don't"), "b\"don't\"");
        assert_eq!(quoted_bytes(b"'\""), r#"b'\'"'"#);
    }

    /// The results come from `re.search` with the same patterns.
    #[test]
    fn a_pattern_knows_the_spaces_and_the_letters_of_python() {
        assert!(pattern(r"^a\sb[\s]c$").is_match("a\u{1c}b\u{1f}c"));
        assert!(!pattern(r"\S").is_match("\u{1d} "));
        assert!(pattern(r"^[^\w:]\w$").is_match("\u{301}½"));
    }

    #[test]
    fn an_empty_group_of_python_is_not_true() {
        for mark in ["$tuple", "$set", "$map", "$bytes"] {
            assert!(!is_true(&json!({mark: []})), "{mark}");
            assert!(is_true(&json!({mark: [0]})), "{mark}");
        }
        assert!(is_true(&json!({"$ref": 0})));
        assert!(!is_true(&json!({})));
    }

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

    /// The texts come from `json.dumps(…, indent=2)` and `json.dumps(…, sort_keys=True, separators=(",", ":"))`.
    #[test]
    fn json_with_other_layouts_is_written_as_in_python() {
        let value = json!({"b": [1.5e-5, "é\u{7f}"], "a": {}, "B": []});
        assert_eq!(
            json_dumps_pretty(&value).unwrap(),
            "{\n  \"b\": [\n    1.5e-05,\n    \"\\u00e9\\u007f\"\n  ],\n  \"a\": {},\n  \"B\": []\n}"
        );
        assert_eq!(
            json_dumps_compact(&sorted(value)).unwrap(),
            r#"{"B":[],"a":{},"b":[1.5e-05,"\u00e9\u007f"]}"#
        );
    }

    /// The texts come from `repr` with the same values.
    #[test]
    fn values_are_written_as_in_python() {
        let value = json!({
            "it's": [null, true, 2, 2.0, 1e16], "both \" and '": "a\n\\\u{1b}",
            "é😀x\u{301}": "\u{a0}\u{200b}\u{e000}\u{e0001}",
            "t": [{"$tuple": ["", 1]}, {"$tuple": [1]}, {"$float": "nan"}],
        });
        assert_eq!(
            repr(&value),
            r#"{"it's": [None, True, 2, 2.0, 1e+16], 'both " and \'': 'a\n\\\x1b', 'é😀x́': '\xa0\u200b\ue000\U000e0001', 't': [('', 1), (1,), nan]}"#
        );
        assert_eq!(known_repr(&json!([{"$ref": 7}])), None);
        assert_eq!(str_of(&json!("it's")), "it's");
    }

    /// The results come from the same calls in Python.
    #[test]
    fn text_is_read_as_in_python() {
        assert_eq!(strip("\u{1c} a b\u{a0}\n"), "a b");
        assert_eq!(words(" a\u{1f}b  c ").collect::<Vec<_>>(), ["a", "b", "c"]);
        for (text, number) in [(" 12\n", 12), ("+1_000", 1000), ("-5", -5), ("007", 7)] {
            assert_eq!(integer(text), Some(number), "{text}");
        }
        for text in [
            "",
            "+",
            "1__0",
            "_1",
            "1.0",
            "0x1",
            "1 2",
            "99999999999999999999",
        ] {
            assert_eq!(integer(text), None, "{text}");
        }
    }

    /// The results come from `==` and `bool` with the same values.
    #[test]
    fn values_are_compared_as_in_python() {
        for (a, b, is_equal) in [
            (json!(1), json!(1.0), true),
            (json!([true]), json!([1]), true),
            (json!({"a": 0, "b": 1}), json!({"b": 1.0, "a": false}), true),
            (json!("1"), json!(1), false),
            (json!(null), json!(false), false),
            (json!([1]), json!([1, 2]), false),
        ] {
            assert_eq!(equal(&a, &b), is_equal, "{a} {b}");
        }
        for (value, truth) in [
            (json!(0.0), false),
            (json!(""), false),
            (json!("0"), true),
            (json!([[]]), true),
            (json!({}), false),
            (json!({"$set": []}), false),
            (json!({"$tuple": [0]}), true),
        ] {
            assert_eq!(is_true(&value), truth, "{value}");
        }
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
