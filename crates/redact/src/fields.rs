//! Keys in JSON and in a `dict` that Python printed.

use std::sync::LazyLock;

use ferrmes_types::Json;
use serde_json::Value;

use crate::{
    headers,
    keys::{
        JSON_NAMES, is_field_of_key, is_field_of_numeric_key, is_secret_json_field,
        is_secret_value, reads_a_variable,
    },
    mask::mask,
    pattern::{Flags, Found, Pattern, Result, anywhere},
};

/// A name of any field.
const NAME: &str = r"[A-Za-z0-9_.\-]{1,128}+";

pub(crate) fn redact(mut text: String) -> Result<String> {
    if !text.contains(':') {
        return Ok(text);
    }
    if text.contains('"') {
        text = redact_json(text)?;
    }
    if text.contains('\'') {
        text = redact_printed(text)?;
    }
    redact_numbers(text)
}

fn redact_json(mut text: String) -> Result<String> {
    static KNOWN: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[r#"(""#, JSON_NAMES, r#"")\s*:\s*"([^"]+)""#].concat(),
            Flags::IGNORE_CASE,
        )
    });
    /// The same in a JSON text that is itself a value of JSON. The third group is `\\2` without its first sign, which
    /// ends the name.
    static KNOWN_IN_TEXT: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r#"((\\(\\*))"(?>"#,
                JSON_NAMES,
                r#"\\)\3")\s*:\s*\2"([^"\\]++)\2""#,
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    static ANY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[r#"("("#, NAME, r#")")\s*+:\s*+"((?:[^"\\\n]|\\.)++)""#].concat(),
            Flags::NONE,
        )
    });
    static ANY_IN_TEXT: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[r#"((\\++)"("#, NAME, r#")\2")\s*+:\s*+\2"([^"\\\n]++)\2""#].concat(),
            Flags::NONE,
        )
    });
    text = headers::redact_json(text)?;
    let is_in_text = text.contains("\\\"");
    text = KNOWN.replace(text, |found| {
        let (name, value) = (found.group(1), found.group(2));
        let is_header = name.to_lowercase() == "\"apikey\"";
        if is_header || !is_secret_value(name, value)? {
            return Ok(None);
        }
        Ok(Some(format!("{name}: \"{}\"", mask(value))))
    })?;
    if is_in_text {
        text = KNOWN_IN_TEXT.replace(text, |found| {
            let (name, signs, value) = (found.group(1), found.group(2), found.group(4));
            if !is_secret_value(name, value)? {
                return Ok(None);
            }
            Ok(Some(format!("{name}: {signs}\"{}{signs}\"", mask(value))))
        })?;
    }
    text = ANY.replace(text, |found| {
        let value = found.group(3);
        if !is_secret_json_field(found.group(2), value)? {
            return Ok(None);
        }
        Ok(Some(format!("{}: \"{}\"", found.group(1), mask(value))))
    })?;
    if is_in_text {
        text = ANY_IN_TEXT.replace(text, |found| {
            let (signs, value) = (found.group(2), found.group(4));
            if !is_secret_json_field(found.group(3), value)? {
                return Ok(None);
            }
            let (name, value) = (found.group(1), mask(value));
            Ok(Some(format!("{name}: {signs}\"{value}{signs}\"")))
        })?;
    }
    Ok(text)
}

/// Hides the keys in a `dict` that Python printed: `{'api_key': '…'}`.
fn redact_printed(text: String) -> Result<String> {
    static FIELD: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r"'(?P<key>[A-Za-z_][A-Za-z0-9_]*)'(?P<sep>\s*:\s*)",
                r"(?:(?P<single_prefix>[bB]?)'(?P<single_value>(?:\\.|[^'\\])+)'",
                r#"|(?P<double_prefix>[bB]?)"(?P<double_value>(?:\\.|[^"\\])+)")"#
            ),
            Flags::NONE,
        )
    });
    FIELD.replace(text, |found| {
        let value = found.get(4).or_else(|| found.get(6));
        let Some(value) = value.filter(|value| {
            let value = value.as_str();
            is_field_of_key(found.group(1))
                && !reads_a_variable(value)
                && !value.contains("***")
                && !value.starts_with("«redacted:")
        }) else {
            return Ok(None);
        };
        Ok(Some(found.with(value.range(), "***")))
    })
}

/// Hides a key that has only digits, such as `"api_key": 918273645546372819`.
fn redact_numbers(text: String) -> Result<String> {
    static FIELD: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r#"(?<!\\)(\\*+)(["'])("#,
                NAME,
                r")(\\*+)\2(\s*+:\s*+)-?\d[\d.eE+\-]*+(?![\w.])",
            ]
            .concat(),
            Flags::NONE,
        )
    });
    FIELD.replace(text, |found| {
        let (before, quote, name) = (found.group(1), found.group(2), found.group(3));
        let (signs, sign) = (found.group(4), found.group(5));
        if signs.len() > before.len() || !is_field_of_numeric_key(name)? {
            return Ok(None);
        }
        Ok(Some(format!(
            "{before}{quote}{name}{signs}{quote}{sign}{signs}{quote}***{signs}{quote}"
        )))
    })
}

/// The value of a JSON string, from the text between its quotes. A wrong text stays as it is.
pub(crate) fn json_value(text: &str) -> String {
    Json::parse(&format!("\"{text}\""))
        .ok()
        .and_then(|value| value.to_text())
        .map_or_else(
            || text.to_owned(),
            |value| value.to_string_lossy().into_owned(),
        )
}

/// The key of a JSON string, hidden, as a text between quotes.
pub(crate) fn mask_json(value: &str) -> String {
    let quoted = Value::String(mask(value)).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// Hides the value of a header in JSON, which is the second group.
pub(crate) fn hide_json_value(found: &Found<'_>, value: &str) -> String {
    found.with(found.place(2), &mask_json(value))
}
