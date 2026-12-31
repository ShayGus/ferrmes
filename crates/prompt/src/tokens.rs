//! Rough token estimation and human-readable numeric formatting.
//!
//! Matches `agent/model_metadata.py` (`CHARS_PER_TOKEN`, `estimate_tokens_rough`)
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

/// Rough chars-per-token ratio for ASCII text.
pub const CHARS_PER_TOKEN: usize = 4;

/// Whether `ch` falls in the CJK/Hangul/Kana token-dense Unicode ranges from
/// `agent/model_metadata.py::_CJK_DENSE_RE`.
#[must_use]
pub const fn is_cjk_token_dense_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{1100}'..='\u{11ff}'
            | '\u{2e80}'..='\u{9fff}'
            | '\u{a960}'..='\u{a97f}'
            | '\u{ac00}'..='\u{d7af}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ffef}'
    )
}

/// Rough token estimate: CJK/Hangul/Kana codepoints ~1 token each; everything else
/// `ceil(UTF-8 bytes / 4)`.
///
/// Mirrors `agent/model_metadata.py::estimate_tokens_rough` of Hermes v1.0.8.
#[must_use]
pub fn estimate_tokens_rough(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    if text.is_ascii() {
        return text.len().saturating_add(3) / CHARS_PER_TOKEN;
    }
    let mut dense = 0usize;
    let mut other_bytes = 0usize;
    for ch in text.chars() {
        if is_cjk_token_dense_char(ch) {
            dense += 1;
        } else {
            other_bytes += ch.len_utf8();
        }
    }
    dense + (other_bytes.saturating_add(3) / CHARS_PER_TOKEN)
}

/// Format an unsigned integer with ASCII comma thousands separators (Python `{n:,}`).
#[must_use]
pub fn format_commas(value: u64) -> String {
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

/// Format a byte count as `{n / 1024:.1f} KB` matching `hermes_cli/prompt_size.py::_fmt_kb`.
#[must_use]
pub fn format_kb(bytes: usize) -> String {
    // Python formats `n / 1024` with round-half-to-even (`.1f`), same as IEEE-754 formatting in Rust.
    #[expect(
        clippy::cast_precision_loss,
        reason = "display-only KB formatting matching Python float division"
    )]
    let kb = (bytes as f64) / 1024.0;
    format!("{kb:.1} KB")
}

/// Serialize a JSON value with Python's default `json.dumps(val, ensure_ascii=False)`
/// spacing (`", "` and `": "`), so byte counts match `hermes_cli/prompt_size.py` and
/// `agent/context_breakdown.py`.
#[must_use]
pub fn python_json_dumps(value: &serde_json::Value) -> String {
    let mut out = String::new();
    write_python_json(value, &mut out);
    out
}

fn write_python_json(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::Null => out.push_str("null"),
        serde_json::Value::Bool(true) => out.push_str("true"),
        serde_json::Value::Bool(false) => out.push_str("false"),
        serde_json::Value::Number(num) => out.push_str(&num.to_string()),
        serde_json::Value::String(text) => {
            if let Ok(encoded) = serde_json::to_string(text) {
                out.push_str(&encoded);
            }
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_python_json(item, out);
            }
            out.push(']');
        }
        serde_json::Value::Object(map) => {
            out.push('{');
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                if let Ok(encoded) = serde_json::to_string(key) {
                    out.push_str(&encoded);
                }
                out.push_str(": ");
                write_python_json(val, out);
            }
            out.push('}');
        }
    }
}

/// `repr(value)` of Python.
#[must_use]
pub fn python_repr(value: &serde_json::Value) -> String {
    use serde_json::Value;
    let join = |parts: Vec<String>| parts.join(", ");
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) if number.is_f64() => {
            ferrmes_types::float_repr(number.as_f64().unwrap_or(f64::NAN))
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => ferrmes_types::str_repr(text.as_str()),
        Value::Array(items) => format!("[{}]", join(items.iter().map(python_repr).collect())),
        Value::Object(members) => {
            let member = |(name, value): (&String, &Value)| {
                format!(
                    "{}: {}",
                    ferrmes_types::str_repr(name.as_str()),
                    python_repr(value)
                )
            };
            format!("{{{}}}", join(members.iter().map(member).collect()))
        }
    }
}
