//! Python-compatible JSON formatting and numeric helpers matching Hermes Agent v1.0.8.
//!
//! Portions of formatting rules match Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::io::{self, Write};

use ferrmes_types::{Json, JsonError, JsonObject, Wtf8, python_text};
use serde::Serialize;
use serde_json::{Map, Serializer, Value, ser::Formatter};

/// `json.loads(text)`: accepts and refuses the texts that Python does, with the error text of `json.JSONDecodeError`.
///
/// # Errors
///
/// If Python cannot read the text.
pub fn json_loads(text: &str) -> Result<Value, JsonError> {
    Json::parse(text).map(|json| json_to_value(&json))
}

/// How deep the functions of this file go into a value. Python stops at the size of its stack.
const DEEPEST_LEVEL: usize = 256;

/// The value as `serde_json` holds it. That type has no half of a surrogate pair, no `NaN` and no infinity, which
/// Python has: they become U+FFFD (as in each chat message of Hermes) and `null`.
#[must_use]
pub fn json_to_value(json: &Json) -> Value {
    value_to_level(json, DEEPEST_LEVEL)
}

fn value_to_level(json: &Json, levels: usize) -> Value {
    if let Ok(value) = serde_json::from_str(json.as_str()) {
        return value;
    }
    let Some(levels) = levels.checked_sub(1) else {
        return Value::Null;
    };
    if let Some(items) = json.to_items() {
        return items
            .iter()
            .map(|item| value_to_level(item, levels))
            .collect();
    }
    if let Some(members) = json.to_object() {
        let members = members
            .iter()
            .map(|(name, value)| (lossy(name), value_to_level(value, levels)));
        return Value::Object(members.collect());
    }
    json.to_text()
        .map_or(Value::Null, |text| Value::String(lossy(&text)))
}

/// The value with each text and each name in the form of [`python_text`], which keeps half of a surrogate pair.
#[must_use]
pub fn json_to_python_value(json: &Json) -> Value {
    python_value_to_level(json, DEEPEST_LEVEL)
}

fn python_value_to_level(json: &Json, levels: usize) -> Value {
    if let Some(text) = json.to_text() {
        return Value::String(python_text::of_python(&text));
    }
    let Some(levels) = levels.checked_sub(1) else {
        return Value::Null;
    };
    if let Some(items) = json.to_items() {
        let items = items.iter();
        return items
            .map(|item| python_value_to_level(item, levels))
            .collect();
    }
    json.to_object().map_or_else(
        || json_to_value(json),
        |members| {
            let members = members.iter().map(|(name, value)| {
                let name = python_text::of_python(name);
                (name, python_value_to_level(value, levels))
            });
            Value::Object(members.collect())
        },
    )
}

/// `_sanitize_surrogates`: U+FFFD in place of each half of a surrogate pair.
pub(crate) fn lossy(text: &Wtf8) -> String {
    text.to_string_lossy().into_owned()
}

/// `json.dumps(value, separators=(",", ":"))`.
#[must_use]
pub fn compact_ascii_json(json: &Json) -> String {
    let mut out = String::with_capacity(json.as_str().len());
    let mut in_string = false;
    let mut is_escaped = false;
    let mut after_separator = false;
    for ch in json.as_str().chars() {
        // The text of a `Json` has exactly one space after each separator.
        if std::mem::take(&mut after_separator) && ch == ' ' {
            continue;
        }
        out.push(ch);
        if in_string {
            if is_escaped {
                is_escaped = false;
            } else if ch == '\\' {
                is_escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else {
            after_separator = matches!(ch, ',' | ':');
        }
    }
    out
}

/// `json.dumps(value, sort_keys=True)`. Python orders the names by their code points.
#[must_use]
pub fn sorted_ascii_json(json: &Json) -> Json {
    sorted_to_level(json, DEEPEST_LEVEL)
}

fn sorted_to_level(json: &Json, levels: usize) -> Json {
    let Some(levels) = levels.checked_sub(1) else {
        return json.clone();
    };
    if let Some(items) = json.to_items() {
        return items
            .iter()
            .map(|item| sorted_to_level(item, levels))
            .collect();
    }
    let Some(members) = json.to_object() else {
        return json.clone();
    };
    let mut members: Vec<_> = members
        .iter()
        .map(|(name, value)| (name.to_owned(), sorted_to_level(value, levels)))
        .collect();
    members.sort_by(|(a, _), (b, _)| a.cmp(b));
    Json::from(&members.into_iter().collect::<JsonObject>())
}

/// Formats a value as Python `json.dumps(value, ensure_ascii=False)`:
/// `", "` between items and `": "` after keys, keeping UTF-8 characters unescaped.
#[must_use]
pub fn python_json(value: &impl Serialize) -> String {
    let mut bytes = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut bytes, PythonSpaces);
    if value.serialize(&mut serializer).is_err() {
        return String::new();
    }
    String::from_utf8(bytes).unwrap_or_default()
}

/// Formats a JSON value as Python `json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`.
#[must_use]
pub fn canonical_json(value: &Value) -> String {
    let sorted = sort_json_keys(value);
    let mut bytes = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut bytes, PythonCompact);
    if sorted.serialize(&mut serializer).is_err() {
        return String::new();
    }
    String::from_utf8(bytes).unwrap_or_default()
}

/// `json.dumps(value, ensure_ascii=False, indent=1, sort_keys=True)`.
#[must_use]
pub fn python_json_indent_1_sorted(json: &Json) -> String {
    let mut out = String::new();
    push_lines(&mut out, &sorted_ascii_json(json), 1, 0);
    out
}

/// `json.dumps(value, ensure_ascii=False, indent=2)`.
#[must_use]
pub fn python_json_indent_2(json: &Json) -> String {
    let mut out = String::new();
    push_lines(&mut out, json, 2, 0);
    out
}

/// Writes a value with one member on each line. `step` is the number of spaces for each level.
fn push_lines(out: &mut String, json: &Json, step: usize, level: usize) {
    fn new_line(out: &mut String, spaces: usize) {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', spaces));
    }

    let is_empty = matches!(json.as_str(), "[]" | "{}");
    if is_empty || level >= DEEPEST_LEVEL {
        out.push_str(json.as_str());
        return;
    }
    let inner = (level + 1) * step;
    if let Some(items) = json.to_items() {
        out.push('[');
        for (place, item) in items.iter().enumerate() {
            out.push_str(if place > 0 { "," } else { "" });
            new_line(out, inner);
            push_lines(out, item, step, level + 1);
        }
        new_line(out, level * step);
        out.push(']');
    } else if let Some(members) = json.to_object() {
        out.push('{');
        for (place, (name, value)) in members.iter().enumerate() {
            out.push_str(if place > 0 { "," } else { "" });
            new_line(out, inner);
            out.push_str(&python_json(&lossy(name)));
            out.push_str(": ");
            push_lines(out, value, step, level + 1);
        }
        new_line(out, level * step);
        out.push('}');
    } else if let Some(text) = json.to_text() {
        out.push_str(&python_json(&lossy(&text)));
    } else {
        out.push_str(json.as_str());
    }
}

/// Recursively sorts all JSON object keys in ascending UTF-8/Unicode code-point order,
/// matching Python's `sort_keys=True`.
#[must_use]
pub fn sort_json_keys(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(sort_json_keys).collect()),
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by_key(|(a, _)| *a);
            let mut sorted = Map::with_capacity(entries.len());
            for (k, v) in entries {
                sorted.insert(k.clone(), sort_json_keys(v));
            }
            Value::Object(sorted)
        }
        other => other.clone(),
    }
}

/// Formats a non-negative integer with ASCII comma thousands separators, matching Python's `{n:,}`.
#[must_use]
pub fn format_with_commas(value: usize) -> String {
    let digits = value.to_string();
    let len = digits.len();
    if len <= 3 {
        return digits;
    }
    let mut out = String::with_capacity(len + (len - 1) / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Formats a float in Python's `json.dumps` style (via `ferrmes_types::python_float`).
fn write_python_f64<W: Write + ?Sized>(writer: &mut W, value: f64) -> io::Result<()> {
    writer.write_all(ferrmes_types::python_float(value).as_bytes())
}

struct PythonSpaces;

impl Formatter for PythonSpaces {
    fn write_f64<W: Write + ?Sized>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        write_python_f64(writer, value)
    }

    fn write_f32<W: Write + ?Sized>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        write_python_f64(writer, value.into())
    }

    fn begin_array_value<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }
}

struct PythonCompact;

impl Formatter for PythonCompact {
    fn write_f64<W: Write + ?Sized>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        write_python_f64(writer, value)
    }

    fn write_f32<W: Write + ?Sized>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        write_python_f64(writer, value.into())
    }
}

/// `ch.isspace()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// `text.strip()`
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `int(text)`, for a number with the digits 0 to 9.
#[must_use]
pub fn python_int(text: &str) -> Option<i128> {
    let digits = strip(text);
    let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(digits);
    let between_digits =
        !unsigned.starts_with('_') && !unsigned.ends_with('_') && !unsigned.contains("__");
    between_digits
        .then(|| digits.replace('_', "").parse().ok())
        .flatten()
}

/// `type(value).__name__`
#[must_use]
pub fn python_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `str(value)`
pub(crate) fn python_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => python_repr(other),
    }
}

/// `repr(value)`
pub fn python_repr(value: &Value) -> String {
    let join = |parts: Vec<String>| parts.join(", ");
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) if number.is_f64() => {
            ferrmes_types::float_repr(number.as_f64().unwrap_or(f64::NAN))
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => ferrmes_types::str_repr(Wtf8::new(text.as_str())),
        Value::Array(items) => format!("[{}]", join(items.iter().map(python_repr).collect())),
        Value::Object(members) => {
            let member = |(name, value): (&String, &Value)| {
                let name = ferrmes_types::str_repr(Wtf8::new(name.as_str()));
                format!("{name}: {}", python_repr(value))
            };
            format!("{{{}}}", join(members.iter().map(member).collect()))
        }
    }
}

/// Computes SHA-256 hex digest of a string (UTF-8 bytes), returning a lowercase 64-char hex string.
#[must_use]
pub fn sha256_hex(input: &str) -> String {
    sha256_hex_of_bytes(input.as_bytes())
}

pub(crate) fn sha256_hex_of_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    base16ct::lower::encode_string(&Sha256::digest(bytes))
}

/// Compiles a compile-time constant regex pattern.
#[must_use]
pub(crate) fn compile_regex(pattern: &str) -> regex::Regex {
    #[expect(clippy::expect_used, reason = "compile-time constant regex pattern")]
    regex::Regex::new(pattern).expect("valid static regex")
}

/// Compiles a compile-time constant lookaround regex pattern via `fancy-regex`.
#[must_use]
pub(crate) fn compile_fancy_regex(pattern: &str) -> fancy_regex::Regex {
    #[expect(
        clippy::expect_used,
        reason = "compile-time constant fancy-regex pattern"
    )]
    fancy_regex::Regex::new(pattern).expect("valid static fancy-regex")
}
