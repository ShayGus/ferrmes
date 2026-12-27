//! Numbers in cells.

use rusqlite::types::ValueRef;
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::StoreError;

use super::{repr::cell_repr, text::is_whitespace};

/// `int(text.strip())`, as decimal digits. Python has no limit for the size of the number, only for its digits.
pub(crate) fn parse_integer(text: &str) -> Option<String> {
    let text = text.trim_matches(is_whitespace);
    let number = number_text(ValueRef::Text(text.as_bytes()))?;
    let digits = number.strip_prefix(['+', '-']).unwrap_or(&number);
    if !is_integer(digits) {
        return None;
    }
    let sign = if number.starts_with('-') { "-" } else { "" };
    match digits.trim_start_matches('0') {
        "" => Some("0".to_owned()),
        digits => Some(format!("{sign}{digits}")),
    }
}

/// `int(cell)`. Nothing in a file is as large as the limits of the result, so a larger number becomes the limit.
pub(crate) fn cell_to_int(cell: ValueRef<'_>) -> Result<i128, StoreError> {
    let text = match cell {
        ValueRef::Null => {
            return Err(StoreError::WrongType(
                "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'".to_owned(),
            ));
        }
        ValueRef::Integer(number) => return Ok(number.into()),
        // `SQLite` keeps no such value in an id or in a text.
        ValueRef::Text(bytes) => str::from_utf8(bytes).ok(),
        ValueRef::Blob(bytes) if bytes.is_ascii() => str::from_utf8(bytes).ok(),
        ValueRef::Real(_) | ValueRef::Blob(_) => None,
    };
    let number = text.and_then(parse_integer);
    let number = number.ok_or_else(|| StoreError::InvalidNumber(cell_repr(cell)))?;
    let limit = if number.starts_with('-') {
        i128::MIN
    } else {
        i128::MAX
    };
    Ok(number.parse().unwrap_or(limit))
}

/// The number as a value of a statement.
pub(crate) fn for_sqlite(number: i128) -> Result<i64, StoreError> {
    number.try_into().map_err(|_| StoreError::TooLarge)
}

pub(crate) fn parse_hex(text: &str) -> Option<u32> {
    let text: String = text.trim().chars().map(to_ascii).collect();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(&text);
    let digits = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .map_or(digits, |rest| rest.strip_prefix('_').unwrap_or(rest));
    if digits
        .split('_')
        .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    let value = u32::from_str_radix(&digits.replace('_', ""), 16).ok()?;
    Some(if text.starts_with('-') {
        value.wrapping_neg()
    } else {
        value
    })
}

fn is_integer(digits: &str) -> bool {
    (1..=4300).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// Checks Python’s `int(value or 0)` and returns only the error.
pub(crate) fn check_integer(cell: ValueRef<'_>) -> Result<(), StoreError> {
    match cell {
        ValueRef::Real(value) if value.is_infinite() => Err(StoreError::InfiniteInteger),
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) if !bytes.is_empty() => {
            let text = number_text(cell).ok_or(StoreError::InvalidInteger)?;
            let digits = text.strip_prefix(['+', '-']).unwrap_or(&text);
            if is_integer(digits) {
                Ok(())
            } else {
                Err(StoreError::InvalidInteger)
            }
        }
        _ => Ok(()),
    }
}

/// `float(cell)`. Python reads a number from a text and from bytes too.
pub(crate) fn cell_to_f64(cell: ValueRef<'_>) -> Option<f64> {
    match cell {
        ValueRef::Null => None,
        #[expect(clippy::cast_precision_loss, reason = "Python rounds in the same way")]
        ValueRef::Integer(number) => Some(number as f64),
        ValueRef::Real(number) => Some(number),
        ValueRef::Text(_) | ValueRef::Blob(_) => number_text(cell)?.parse().ok(),
    }
}

fn number_text(cell: ValueRef<'_>) -> Option<String> {
    let converted;
    let text = match cell {
        ValueRef::Text(bytes) => {
            converted = str::from_utf8(bytes)
                .ok()?
                .chars()
                .map(to_ascii)
                .collect::<String>();
            converted.as_str()
        }
        ValueRef::Blob(bytes) => str::from_utf8(bytes).ok()?,
        _ => return None,
    };
    let text = text.trim_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    let parts: Vec<_> = text.split('_').collect();
    let is_digit = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_digit());
    let is_between_digits = parts.array_windows().all(|[before, after]| {
        is_digit(before.chars().next_back()) && is_digit(after.chars().next())
    });
    if !is_between_digits {
        return None;
    }
    Some(parts.concat())
}

/// Python also reads the white space and the decimal digits of other scripts.
fn to_ascii(ch: char) -> char {
    let is_digit = |code: u32| {
        let ch = char::from_u32(code);
        ch.is_some_and(|ch| get_general_category(ch) == GeneralCategory::DecimalNumber)
    };
    let code = u32::from(ch);
    if ch.is_ascii() {
        ch
    } else if ch.is_whitespace() {
        ' '
    } else if is_digit(code) {
        // Unicode has the ten digits of a script side by side, from 0 to 9.
        let before = (1..=code).take_while(|back| is_digit(code - back)).count();
        char::from(b"0123456789"[before % 10])
    } else {
        '?'
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    /// The numbers come from Python 3.14.
    #[test]
    fn a_text_is_read_as_in_python() {
        for (text, number) in [
            (" \t\x0b1_0.5_0e1_0\x0c\r\n", Some(10.5e10)),
            ("+.5", Some(0.5)),
            ("5.", Some(5.0)),
            ("1e999", Some(f64::INFINITY)),
            ("-iNf", Some(f64::NEG_INFINITY)),
            ("\u{2009}\u{661}\u{662}.\u{ff15}", Some(12.5)),
            ("\x1c\u{661}", None),
            ("1__0", None),
            ("_1", None),
            ("1_", None),
            ("1_.5", None),
            ("1._5", None),
            ("", None),
            (" ", None),
            ("1 2", None),
            ("0x10", None),
            ("1é", None),
        ] {
            assert_eq!(cell_to_f64(text.into()), number, "{text:?}");
        }
        assert_eq!(cell_to_f64(ValueRef::Blob(b"\x0b12 ")), Some(12.0));
        assert_eq!(cell_to_f64(ValueRef::Blob("\u{661}".as_bytes())), None);
        assert_eq!(cell_to_f64(ValueRef::Blob(b"\xff")), None);
    }

    /// The check sum of the digits `str(unicodedata.decimal(ch))` for each character of the category `Nd`.
    #[test]
    fn each_digit_has_its_value() {
        let digits: String = ('\0'..=char::MAX)
            .filter(|ch| get_general_category(*ch) == GeneralCategory::DecimalNumber)
            .map(to_ascii)
            .collect();
        assert_eq!(
            base16ct::lower::encode_string(&Sha256::digest(digits)),
            "a40e304eeb3e7f2548a1070c9be03662c9cede8d64eb0ad7836395bfb17c30c9"
        );
    }
}
