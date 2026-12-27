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

/// One character of a string for a file in UTF-8. Only the characters that JSON does not allow have an escape.
pub(super) fn push_control(json: &mut String, ch: char) {
    match u16::try_from(u32::from(ch)) {
        Ok(unit) if ch < ' ' || matches!(ch, '"' | '\\') => push_unit(json, unit),
        _ => json.push(ch),
    }
}

/// Python writes `1e-05` and `1e+16`, where Rust writes `1e-5` and `1e16`.
#[must_use]
pub fn float(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_owned();
    }
    if number.is_infinite() {
        let sign = if number < 0.0 { "-" } else { "" };
        return format!("{sign}Infinity");
    }
    let mut buffer = zmij::Buffer::new();
    let text = buffer.format_finite(number);
    if let Some((digits, exponent)) = text.split_once('e')
        && let Ok(power) = exponent.parse::<i32>()
    {
        return format!("{digits}e{power:+03}");
    }
    if number != 0.0 && number.abs() < 1e-4 {
        let sign = if number < 0.0 { "-" } else { "" };
        let fraction = text.trim_start_matches('-').trim_start_matches("0.");
        let digits = fraction.trim_start_matches('0');
        let power = fraction.len() - digits.len() + 1;
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        return format!("{sign}{first}{point}{rest}e-{power:02}");
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts come from Python 3.14.
    #[test]
    fn numbers_are_written_as_in_python() {
        for (number, text) in [
            (-0.0, "-0.0"),
            (100_000.0, "100000.0"),
            (1_000_000_000_000_000.0 + 0.25, "1000000000000000.2"),
            (1_000_000_000_000_000.0 + 0.75, "1000000000000000.8"),
            (-8_192.0 - 1.0 / 8_192.0, "-8192.000122070312"),
            (-1.23e-5, "-1.23e-05"),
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
