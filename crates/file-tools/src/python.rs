//! What Python does with a text in another way than Rust, and the text of a file that is not all UTF-8.

pub(crate) use ferrmes_types::python_text::{
    decode, encode, encode_error, escaped, lone_half, repr, shown,
};
use unicode_general_category::{GeneralCategory, get_general_category};

/// `int` takes no text with more digits.
const MOST_DIGITS: usize = 4300;

/// `ch.isspace()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// `text.strip()`
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text.lstrip()`
pub(crate) fn strip_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// `text.rstrip()`
pub(crate) fn strip_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// `not text.strip()`
pub(crate) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// The digit from 0 to 9 for a digit of any script. In Unicode, the ten digits of a script always stand together.
pub(crate) fn decimal_digit(ch: char) -> Option<char> {
    if ch.is_ascii() {
        return ch.is_ascii_digit().then_some(ch);
    }
    let is_digit = |ch: &char| get_general_category(*ch) == GeneralCategory::DecimalNumber;
    if !is_digit(&ch) {
        return None;
    }
    let before = ('\0'..ch).rev().take_while(is_digit).count();
    char::from_digit(u32::try_from(before % 10).ok()?, 10)
}

/// The signs besides the digits of a script that `str.isdigit()` takes. `int` does not know them.
fn is_only_like_a_digit(ch: char) -> bool {
    matches!(
        ch,
        '\u{b2}'
            | '\u{b3}'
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

/// `int(text)` where `text.isdigit()`, and nothing for another text. The number has no zeros at its start, and no limit
/// for its size.
///
/// # Errors
///
/// The text of the `ValueError` of Python.
pub(crate) fn number_of_digits(text: &str) -> Result<Option<String>, String> {
    if text.is_empty()
        || !text
            .chars()
            .all(|ch| is_only_like_a_digit(ch) || decimal_digit(ch).is_some())
    {
        return Ok(None);
    }
    let digits: String = text
        .chars()
        .map(decimal_digit)
        .collect::<Option<_>>()
        .ok_or_else(|| format!("invalid literal for int() with base 10: {}", repr(text)))?;
    if digits.len() > MOST_DIGITS {
        return Err(format!(
            "Exceeds the limit ({MOST_DIGITS} digits) for integer string conversion: value has {} digits; use \
             sys.set_int_max_str_digits() to increase the limit",
            digits.len()
        ));
    }
    let start = digits.len() - digits.trim_start_matches('0').len();
    Ok(Some(digits[start.min(digits.len() - 1)..].to_owned()))
}

/// The number after `digits`, which come from [`number_of_digits`].
pub(crate) fn next_number(digits: &str) -> String {
    let rest = digits.trim_end_matches('9');
    let nines = digits.len() - rest.len();
    let (before, last) = rest.split_at(rest.len().saturating_sub(1));
    let raised = last.bytes().next().map_or('1', |last| char::from(last + 1));
    format!("{before}{raised}{}", "0".repeat(nines))
}

/// `len(text)`
pub(crate) fn length(text: &str) -> usize {
    text.chars().count()
}

/// `text[:count]`
pub(crate) fn first_chars(text: &str, count: usize) -> &str {
    &text[..forward(text, 0, count)]
}

/// The place `count` characters after `from`, or the end of the text.
pub(crate) fn forward(text: &str, from: usize, count: usize) -> usize {
    text[from..]
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(at, _)| from + at)
}

/// The place `count` characters before `from`, or the start of the text.
pub(crate) fn backward(text: &str, from: usize, count: usize) -> usize {
    if count == 0 {
        return from;
    }
    text[..from]
        .char_indices()
        .rev()
        .nth(count - 1)
        .map_or(0, |(at, _)| at)
}

/// `text.splitlines(keepends=True)`. Python knows more line ends than Rust.
pub(crate) fn lines_with_ends(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = match rest.find(ends_line) {
            Some(at) if rest[at..].starts_with("\r\n") => at + 2,
            Some(at) => at + rest[at..].chars().next().map_or(0, char::len_utf8),
            None => rest.len(),
        };
        let line;
        (line, rest) = rest.split_at(end);
        Some(line)
    })
}

/// `text.splitlines()`
pub(crate) fn lines(text: &str) -> impl Iterator<Item = &str> {
    lines_with_ends(text).map(|line| {
        line.strip_suffix("\r\n")
            .or_else(|| line.strip_suffix(ends_line))
            .unwrap_or(line)
    })
}

fn ends_line(ch: char) -> bool {
    matches!(ch, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// `text.isprintable()`
pub(crate) fn is_printable(text: &str) -> bool {
    // `repr` writes an escape for each character that has no picture, and for the backslash and the quotes.
    let plain: String = text
        .chars()
        .filter(|ch| !matches!(ch, '\\' | '\''))
        .collect();
    repr(&plain).len() == plain.len() + 2
}

/// `f"{number:,}"`
pub(crate) fn with_commas(number: impl TryInto<usize>) -> String {
    ferrmes_tools::json_fmt::format_with_commas(number.try_into().unwrap_or(usize::MAX))
}

/// `hashlib.sha256(bytes).hexdigest()`
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    base16ct::lower::encode_string(&Sha256::digest(bytes))
}

/// `os.strerror`
pub(crate) fn reason(error: &std::io::Error) -> String {
    let text = error.to_string();
    let Some(number) = error.raw_os_error() else {
        return text;
    };
    text.strip_suffix(&format!(" (os error {number})"))
        .map_or(text.clone(), str::to_owned)
}

/// `str(error)` of an `OSError` for one file.
pub(crate) fn os_error(error: &std::io::Error, path: &str) -> String {
    match error.raw_os_error() {
        Some(number) => format!("[Errno {number}] {}: {}", reason(error), repr(path)),
        None => reason(error),
    }
}

/// `type(value).__name__`
pub(crate) fn type_name(value: &serde_json::Value) -> &'static str {
    use serde_json::Value;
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

/// `repr(value)`
pub(crate) fn repr_of(value: &serde_json::Value) -> String {
    use serde_json::Value;
    let list = |items: Vec<String>| items.join(", ");
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number
            .as_f64()
            .filter(|_| number.is_f64())
            .map_or_else(|| number.to_string(), ferrmes_types::float_repr),
        Value::String(text) => repr(text),
        Value::Array(items) => format!("[{}]", list(items.iter().map(repr_of).collect())),
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| format!("{}: {}", repr(name), repr_of(value)));
            format!("{{{}}}", list(fields.collect()))
        }
    }
}

/// The `TypeError` of `Path(value)`
pub(crate) fn no_path(value: &serde_json::Value) -> String {
    format!(
        "argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{}'",
        type_name(value)
    )
}

/// The `AttributeError` of `value.name`
pub(crate) fn no_attribute(value: &serde_json::Value, name: &str) -> String {
    format!("'{}' object has no attribute '{name}'", type_name(value))
}

/// The `TypeError` of `text in value`
pub(crate) fn no_container(value: &serde_json::Value) -> String {
    format!(
        "argument of type '{}' is not a container or iterable",
        type_name(value)
    )
}

/// The `TypeError` of `re` for a value that is no text
pub(crate) fn no_string(value: &serde_json::Value) -> String {
    format!(
        "expected string or bytes-like object, got '{}'",
        type_name(value)
    )
}

/// The `TypeError` for a list or an object as a "set element" or as a "dict key".
pub(crate) fn not_hashable(value: &serde_json::Value, place: &str) -> Option<String> {
    let kind = type_name(value);
    (value.is_array() || value.is_object())
        .then(|| format!("cannot use '{kind}' as a {place} (unhashable type: '{kind}')"))
}

/// `bool(value)`
pub(crate) fn is_true(value: &serde_json::Value) -> bool {
    use serde_json::Value;
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

/// `int(value)` for a number of lines, or nothing where Python has a `TypeError` or a `ValueError`.
pub(crate) fn whole_number(value: &serde_json::Value) -> Option<i64> {
    use serde_json::Value;
    match value {
        Value::Bool(value) => Some(i64::from(*value)),
        Value::Number(number) => number.as_i64().or_else(|| {
            // Rust keeps a number that is too large at the end of the range, and no file has so many lines.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "`int` drops the part after the point too"
            )]
            number.as_f64().map(|number| number as i64)
        }),
        Value::String(text) => {
            let text = strip(text);
            let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
            if digits.split('_').any(str::is_empty) {
                return None;
            }
            let number = number_of_digits(&digits.replace('_', "")).ok()??;
            let number: i64 = number.parse().unwrap_or(i64::MAX);
            Some(if text.starts_with('-') {
                -number
            } else {
                number
            })
        }
        _ => None,
    }
}

/// The error of Python for bytes that are no text.
pub(crate) fn utf8_error(bytes: &[u8], error: &std::str::Utf8Error) -> String {
    let start = error.valid_up_to();
    let damage = &bytes[start..];
    let (length, reason) = match (error.error_len(), damage) {
        (None, _) => (damage.len(), "unexpected end of data"),
        (Some(_), [0x80..0xC2 | 0xF5.., ..]) => (1, "invalid start byte"),
        (Some(length), _) => (length, "invalid continuation byte"),
    };
    let what = match damage {
        [byte, ..] if length == 1 => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", start + length - 1),
    };
    format!("'utf-8' codec can't decode {what}: {reason}")
}
