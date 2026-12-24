use std::fmt::Write as _;

use rustpython_wtf8::Wtf8;

/// Writes the start of a text, up to the first character that has an escape. Returns the length of that start.
///
/// Most characters have no escape, and one copy of all of them is much faster than a copy of each.
pub(super) fn push_plain(json: &mut String, text: &Wtf8) -> usize {
    let is_plain = |byte: &u8| matches!(byte, b' '..=b'~') && !matches!(byte, b'"' | b'\\');
    let bytes = text.as_bytes();
    let length = bytes.iter().take_while(|byte| is_plain(byte)).count();
    json.push_str(str::from_utf8(&bytes[..length]).unwrap_or_default());
    length
}

/// One UTF-16 unit of a string. Python writes only ASCII, and each half of a surrogate pair by itself.
pub(super) fn push_unit(json: &mut String, unit: u16) {
    match u8::try_from(unit) {
        Ok(b'"') => json.push_str("\\\""),
        Ok(b'\\') => json.push_str("\\\\"),
        Ok(b'\n') => json.push_str("\\n"),
        Ok(b'\r') => json.push_str("\\r"),
        Ok(b'\t') => json.push_str("\\t"),
        Ok(b'\x08') => json.push_str("\\b"),
        Ok(b'\x0c') => json.push_str("\\f"),
        Ok(ascii @ b' '..=b'~') => json.push(ascii.into()),
        _ => {
            let written = write!(json, "\\u{unit:04x}");
            debug_assert!(written.is_ok(), "a String takes each text");
        }
    }
}

/// Python writes `1e-05` and `1e+16`, where Rust writes `1e-5` and `1e16`.
pub(super) fn float(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_owned();
    }
    if number.is_infinite() {
        let sign = if number < 0.0 { "-" } else { "" };
        return format!("{sign}Infinity");
    }
    let text = format!("{number:e}");
    match text
        .split_once('e')
        .map(|(digits, exponent)| (digits, exponent.parse::<i32>()))
    {
        Some((digits, Ok(exponent))) if !(-4..16).contains(&exponent) => {
            let sign = if exponent < 0 { '-' } else { '+' };
            format!("{digits}e{sign}{size:02}", size = exponent.abs())
        }
        _ => format!("{number:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts come from Python 3.14.
    #[test]
    fn numbers_are_written_as_in_python() {
        for (number, text) in [
            (0.1, "0.1"),
            (1.0, "1.0"),
            (0.0001, "0.0001"),
            (1e-5, "1e-05"),
            (5e-324, "5e-324"),
            (9_999_999_999_999_998.0, "9999999999999998.0"),
            (1e16, "1e+16"),
            (123_456_789_012_345_680.0, "1.2345678901234568e+17"),
            (1.5e300, "1.5e+300"),
            (-1_798_040_474.654_014, "-1798040474.654014"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(float(number), text);
        }
    }
}
