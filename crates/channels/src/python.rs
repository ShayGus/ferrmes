//! What Python does in another way than Rust. The rest of the package does not know these rules.

pub(crate) mod mime;
pub(crate) mod pattern;

use std::{fmt::Write as _, net::SocketAddr};

pub use ferrmes_settings::overlay_json as overlay;
pub(crate) use ferrmes_settings::{os_error, os_error_text, utf8_error};

use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};

/// The name that `aiohttp` gives to itself, as a client and as a server.
pub(crate) const PROGRAM: &str = "Python/3.14 aiohttp/3.14.5";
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

/// Python reads no longer number from a text.
const MOST_DIGITS: usize = 4300;

/// `int(text)`, or the text of the error. A number of Python can have thousands of digits, so it stays a text here.
///
/// # Errors
/// Returns Python's `ValueError` text when `text` is not a base-10 integer or exceeds 4300 digits.
pub fn parse_int(text: &str) -> Result<String, String> {
    let number: String = strip(text)
        .chars()
        .map(|ch| decimal_digit(ch).unwrap_or(ch))
        .collect();
    let (sign, digits) = match number.split_at_checked(1) {
        Some(("-", digits)) => ("-", digits),
        Some(("+", digits)) => ("", digits),
        _ => ("", number.as_str()),
    };
    // One underscore can stand between two digits.
    let is_right =
        |group: &str| !group.is_empty() && group.bytes().all(|digit| digit.is_ascii_digit());
    if !digits.split('_').all(is_right) {
        let text = str_repr(text);
        return Err(format!("invalid literal for int() with base 10: {text}"));
    }
    let digits = digits.replace('_', "");
    if digits.len() > MOST_DIGITS {
        return Err(format!(
            "Exceeds the limit ({MOST_DIGITS} digits) for integer string conversion: value has {} digits; use \
             sys.set_int_max_str_digits() to increase the limit",
            digits.len(),
        ));
    }
    Ok(match digits.trim_start_matches('0') {
        "" => "0".to_owned(),
        digits => format!("{sign}{digits}"),
    })
}

/// The digit from 0 to 9 for a digit of another script. In Unicode, the ten digits of a script always stand together.
pub(crate) fn decimal_digit(ch: char) -> Option<char> {
    if ch.is_ascii_digit() {
        return Some(ch);
    }
    let is_digit = |ch: &char| get_general_category(*ch) == GeneralCategory::DecimalNumber;
    is_digit(&ch).then_some(())?;
    let before = ('\0'..ch).rev().take_while(is_digit).count();
    char::from_digit(u32::try_from(before % 10).ok()?, 10)
}

/// `ch.isdigit()` in Python: Unicode `DecimalNumber` (`Nd`) plus the `Numeric_Type=Digit` non-decimal characters
/// (superscripts, subscripts, circled and dingbat digits).
pub(crate) fn is_digit(ch: char) -> bool {
    decimal_digit(ch).is_some()
        || matches!(
            ch,
            '\u{b2}'..='\u{b3}'
                | '\u{b9}'
                | '\u{1369}'..='\u{1371}'
                | '\u{19da}'
                | '\u{2070}'
                | '\u{2074}'..='\u{2079}'
                | '\u{2080}'..='\u{2089}'
                | '\u{2460}'..='\u{2468}'
                | '\u{2474}'..='\u{247c}'
                | '\u{2488}'..='\u{2490}'
                | '\u{24ea}'
                | '\u{24f5}'..='\u{24fd}'
                | '\u{24ff}'
                | '\u{2776}'..='\u{277e}'
                | '\u{2780}'..='\u{2788}'
                | '\u{278a}'..='\u{2792}'
                | '\u{10a40}'..='\u{10a43}'
                | '\u{10e60}'..='\u{10e68}'
                | '\u{11052}'..='\u{1105a}'
                | '\u{1f100}'..='\u{1f10a}'
        )
}

/// The text of the error of `text.encode("ascii")`, if there is one.
pub(crate) fn ascii_error(text: &str) -> Option<String> {
    encoding_error(text, "ascii", 128)
}

/// The text of the error of `text.encode("latin-1")`, if there is one.
pub(crate) fn latin1_error(text: &str) -> Option<String> {
    encoding_error(text, "latin-1", 256)
}

/// `codec` has the characters below `end`.
fn encoding_error(text: &str, codec: &str, end: u32) -> Option<String> {
    let is_wrong = |ch: &char| u32::from(*ch) >= end;
    let start = text.chars().position(|ch| is_wrong(&ch))?;
    let wrong = text.chars().skip(start).take_while(is_wrong);
    let place = match wrong.count() {
        1 => {
            let mut character = String::new();
            push_escape(&mut character, text.chars().nth(start)?.into());
            format!("character '{character}' in position {start}")
        }
        count => format!("characters in position {start}-{}", start + count - 1),
    };
    Some(format!(
        "'{codec}' codec can't encode {place}: ordinal not in range({end})"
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

pub(crate) fn integer(text: &str) -> Option<i64> {
    parse_int(text).ok()?.parse().ok()
}

pub(crate) fn as_integer(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(v) => Some(i64::from(*v)),
        Value::String(v) => integer(v),
        Value::Number(v) => v
            .as_i64()
            .or_else(|| format!("{:.0}", v.as_f64()?.trunc()).parse().ok()),
        _ => None,
    }
}

/// Python truth testing of a JSON value.
pub(crate) fn truth(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `str(value)`.
#[must_use]
pub fn json_str(value: &Value) -> String {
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

pub(crate) fn float(input: &str) -> Option<f64> {
    // Python accepts decimal digits from other scripts and one underscore
    // between two digits. Keep leading zeroes in fractional parts.
    let mut digits = String::new();
    for ch in input.trim().chars() {
        if ch.is_ascii() {
            digits.push(ch);
        } else {
            digits.push_str(&parse_int(&ch.to_string()).ok()?);
        }
    }
    let bytes = digits.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'_'
            && (i == 0
                || !bytes[i - 1].is_ascii_digit()
                || !bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            return None;
        }
    }
    digits.replace('_', "").parse().ok()
}

pub(crate) fn managed_dir() -> Option<std::path::PathBuf> {
    ferrmes_settings::managed_dir()
}

#[cfg(test)]
mod tests {
    use std::ops::Add as _;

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
            (" +7_0000\n", Some("70000")),
            ("-1", Some("-1")),
            ("0080", Some("80")),
            ("-0", Some("0")),
            ("", None),
            ("_1", None),
            ("1_", None),
            ("1__0", None),
            ("+-1", None),
            ("8 0", None),
            ("８_０٨०", Some("8080")),
            ("²", None),
            ("9999999999999999999", Some("9999999999999999999")),
            ("-9999999999999999999", Some("-9999999999999999999")),
            ("9999999999999999999_", None),
            ("99999999999999999999x", None),
            ("8.0", None),
        ] {
            assert_eq!(parse_int(text).ok().as_deref(), number, "{text:?}");
        }
        assert_eq!(parse_int(&"0_".repeat(4299).add("0")).unwrap(), "0");
        assert_eq!(
            parse_int(&"0".repeat(4301)).unwrap_err(),
            "Exceeds the limit (4300 digits) for integer string conversion: value has 4301 digits; use \
             sys.set_int_max_str_digits() to increase the limit"
        );
        assert_eq!(
            parse_int("8'0"),
            Err(r#"invalid literal for int() with base 10: "8'0""#.to_owned())
        );
        for ch in ['0', '9', '٢', '８', '²', '³', '¹', '₀', '①', '\u{1f100}'] {
            assert!(is_digit(ch), "expected is_digit({ch:?}) == true");
        }
        for ch in ['a', ' ', '+', '½', '⅓', 'Ⅳ'] {
            assert!(!is_digit(ch), "expected is_digit({ch:?}) == false");
        }
    }

    #[test]
    fn a_text_that_is_not_ascii_has_the_error_of_python() {
        for (text, place) in [
            ("aé", r"character '\xe9' in position 1"),
            ("aéé:é", "characters in position 1-2"),
            ("a👋b", r"character '\U0001f44b' in position 1"),
        ] {
            let error = format!("'ascii' codec can't encode {place}: ordinal not in range(128)");
            assert_eq!(ascii_error(text), Some(error));
        }
        assert_eq!(ascii_error("ACtest:token"), None);
        let error = r"'latin-1' codec can't encode character '\u05d3' in position 1: ordinal not in range(256)";
        assert_eq!(latin1_error("éד"), Some(error.to_owned()));
        assert_eq!(latin1_error("résumé"), None);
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
