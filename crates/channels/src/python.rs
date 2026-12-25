//! What Python does in another way than Rust. The rest of the package does not know these rules.

use std::{fmt::Write as _, io, net::SocketAddr, str::Utf8Error};

use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};

/// The class `\s` of `re`, for a pattern of this package.
pub(crate) const SPACE: &str = r"[\s\x1c-\x1f]";
/// The class `\w` of `re`. The one of Rust has more characters, for example accents that stand alone.
pub(crate) const WORD: &str = r"[\p{L}\p{N}_]";

/// `ch.isspace()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn is_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// If `\w` of `re` takes the character.
pub(crate) fn is_word(ch: char) -> bool {
    use GeneralCategory::{
        DecimalNumber, LetterNumber, LowercaseLetter, ModifierLetter, OtherLetter, OtherNumber,
        TitlecaseLetter, UppercaseLetter,
    };
    ch == '_'
        || matches!(
            get_general_category(ch),
            DecimalNumber
                | LetterNumber
                | LowercaseLetter
                | ModifierLetter
                | OtherLetter
                | OtherNumber
                | TitlecaseLetter
                | UppercaseLetter
        )
}

/// `text.strip()`.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// `data.strip()` for bytes.
pub(crate) fn strip_bytes(mut data: &[u8]) -> &[u8] {
    while let [b' ' | b'\t'..=b'\r', rest @ ..] | [rest @ .., b' ' | b'\t'..=b'\r'] = data {
        data = rest;
    }
    data
}

/// `text.lstrip()`.
pub(crate) fn strip_start(text: &str) -> &str {
    text.trim_start_matches(is_whitespace)
}

/// `text.splitlines()`. Python knows more line ends than Rust.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(is_line_end).unwrap_or(rest.len());
        let (line, tail) = rest.split_at(end);
        rest = tail.strip_prefix("\r\n").unwrap_or_else(|| {
            let mut chars = tail.chars();
            chars.next();
            chars.as_str()
        });
        Some(line)
    })
}

fn is_line_end(ch: char) -> bool {
    matches!(ch, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// `int(text)`, or the text of the error.
pub(crate) fn parse_int(text: &str) -> Result<i64, String> {
    let digits = strip(text);
    let bare = digits.trim_start_matches(['+', '-']);
    // Python takes one underscore between two digits.
    let is_split_well = bare.split('_').all(|part| !part.is_empty());
    if is_split_well && let Ok(number) = digits.replace('_', "").parse() {
        return Ok(number);
    }
    Err(format!(
        "invalid literal for int() with base 10: {}",
        str_repr(text)
    ))
}

/// `repr` of the tuple that Python has for an address.
pub(crate) fn address_repr(address: SocketAddr) -> String {
    let (ip, port) = (address.ip(), address.port());
    match address {
        SocketAddr::V4(_) => format!("('{ip}', {port})"),
        SocketAddr::V6(address) => {
            let (flow, scope) = (address.flowinfo(), address.scope_id());
            format!("('{ip}', {port}, {flow}, {scope})")
        }
    }
}

/// `os.strerror(number)`.
pub(crate) fn os_error_text(number: i32) -> String {
    let text = io::Error::from_raw_os_error(number).to_string();
    let end = format!(" (os error {number})");
    text.strip_suffix(&end).unwrap_or(&text).to_owned()
}

/// `str(OSError(number, os.strerror(number)))`.
pub(crate) fn os_error(number: i32) -> String {
    format!("[Errno {number}] {}", os_error_text(number))
}

/// The text of a `UnicodeDecodeError`.
pub(crate) fn utf8_error(bytes: &[u8], error: Utf8Error) -> String {
    let start = error.valid_up_to();
    let end = error
        .error_len()
        .map_or(bytes.len(), |length| start + length);
    let place = match &bytes[start..end] {
        [byte] => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", end - 1),
    };
    let reason = match (error.error_len(), bytes[start]) {
        (None, _) => "unexpected end of data",
        // No character starts with one of these bytes.
        (Some(_), 0x80..0xc2 | 0xf5..) => "invalid start byte",
        (Some(_), _) => "invalid continuation byte",
    };
    format!("'utf-8' codec can't decode {place}: {reason}")
}

/// `str(value)`.
pub(crate) fn json_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        _ => json_repr(value),
    }
}

/// `repr(value)`.
fn json_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => str_repr(text),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(json_repr).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(fields) => {
            let fields: Vec<_> = fields
                .iter()
                .map(|(name, value)| format!("{}: {}", str_repr(name), json_repr(value)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

/// `type(value).__name__`.
pub(crate) fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `repr(text)`.
pub(crate) fn str_repr(text: &str) -> String {
    // Python takes the quote that needs no escape, if there is one.
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::with_capacity(text.len() + 2);
    repr.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => repr.push_str(r"\\"),
            '\t' => repr.push_str(r"\t"),
            '\n' => repr.push_str(r"\n"),
            '\r' => repr.push_str(r"\r"),
            _ if ch == quote => repr.extend(['\\', ch]),
            _ if is_printable(ch) => repr.push(ch),
            _ => push_escape(&mut repr, ch.into()),
        }
    }
    repr.push(quote);
    repr
}

fn push_escape(repr: &mut String, code: u32) {
    let written = match code {
        0..0x100 => write!(repr, r"\x{code:02x}"),
        0x100..0x1_0000 => write!(repr, r"\u{code:04x}"),
        _ => write!(repr, r"\U{code:08x}"),
    };
    debug_assert!(written.is_ok(), "a String takes each text");
}

/// `ch.isprintable()`.
fn is_printable(ch: char) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, SpaceSeparator, Unassigned,
    };
    ch == ' '
        || !matches!(
            get_general_category(ch),
            Control
                | Format
                | LineSeparator
                | ParagraphSeparator
                | PrivateUse
                | SpaceSeparator
                | Unassigned
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts in these tests come from Python 3.14.
    #[test]
    fn a_text_is_split_at_each_line_end_of_python() {
        for (text, parts) in [
            ("", vec![]),
            ("a", vec!["a"]),
            ("a\n", vec!["a"]),
            ("\na\r\n\r\nb\rc", vec!["", "a", "", "b", "c"]),
            (
                "a\u{b}b\u{c}c\u{1c}d\u{1d}e\u{1e}f\u{1f}g\u{85}h\u{2028}i\u{2029}",
                vec!["a", "b", "c", "d", "e", "f\u{1f}g", "h", "i"],
            ),
        ] {
            assert_eq!(lines(text).collect::<Vec<_>>(), parts, "{text:?}");
        }
    }

    #[test]
    fn a_number_is_read_as_in_python() {
        for (text, number) in [
            (" +7_0000\n", Some(70000)),
            ("-1", Some(-1)),
            ("0080", Some(80)),
            ("", None),
            ("_1", None),
            ("1_", None),
            ("1__0", None),
            ("+-1", None),
            ("8 0", None),
            ("8.0", None),
        ] {
            assert_eq!(parse_int(text).ok(), number, "{text:?}");
        }
        assert_eq!(
            parse_int("8'0"),
            Err(r#"invalid literal for int() with base 10: "8'0""#.to_owned())
        );
    }

    #[test]
    fn texts_have_the_repr_of_python() {
        for (text, repr) in [
            ("", "''"),
            ("it's", r#""it's""#),
            (r#"it's "x""#, r#"'it\'s "x"'"#),
            ("\\ \t\n\r\u{7}\u{a0}é", r"'\\ \t\n\r\x07\xa0é'"),
            ("\u{200b}\u{e000}\u{10ffff}", r"'\u200b\ue000\U0010ffff'"),
        ] {
            assert_eq!(str_repr(text), repr);
        }
    }
}
