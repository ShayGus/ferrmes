//! Keys in JSON and in a `dict` that Python printed.

use std::{collections::HashSet, sync::LazyLock};

use ferrmes_types::{CodePoint, Json, Wtf8};
use serde_json::Value;

use crate::{
    headers,
    keys::{
        JSON_NAMES, is_field_of_key, is_field_of_numeric_key, is_secret_json_field,
        is_secret_value, reads_a_variable,
    },
    mask::Hide,
    pattern::{Flags, Found, Pattern, Result, anywhere},
};

/// A name of any field.
const NAME: &str = r"[A-Za-z0-9_.\-]{1,128}+";

pub(crate) fn redact(
    mut text: String,
    hide: Hide<'_>,
    surrogates: Option<&mut Surrogates<'_>>,
) -> Result<String> {
    if !text.contains(':') {
        return Ok(text);
    }
    if text.contains('"') {
        text = redact_json(text, hide, surrogates)?;
    }
    if text.contains('\'') {
        text = redact_printed(text)?;
    }
    redact_numbers(text)
}

/// Hides the keys of a `dict` in a text of a program where all other settings stay.
pub(crate) fn redact_diagnostic(text: String) -> Result<String> {
    redact_numbers(redact_printed(text)?)
}

fn redact_json(
    mut text: String,
    hide: Hide<'_>,
    surrogates: Option<&mut Surrogates<'_>>,
) -> Result<String> {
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
    text = headers::redact_json(text, hide, surrogates)?;
    let is_in_text = text.contains("\\\"");
    text = KNOWN.replace(text, |found| {
        let (name, value) = (found.group(1), found.group(2));
        let is_header = name.to_lowercase() == "\"apikey\"";
        if is_header || !is_secret_value(name, value)? {
            return Ok(None);
        }
        Ok(Some(format!("{name}: \"{}\"", hide.hide(value))))
    })?;
    if is_in_text {
        text = KNOWN_IN_TEXT.replace(text, |found| {
            let (name, signs, value) = (found.group(1), found.group(2), found.group(4));
            if !is_secret_value(name, value)? {
                return Ok(None);
            }
            Ok(Some(format!(
                "{name}: {signs}\"{}{signs}\"",
                hide.hide(value)
            )))
        })?;
    }
    text = ANY.replace(text, |found| {
        let value = found.group(3);
        if !is_secret_json_field(found.group(2), value)? {
            return Ok(None);
        }
        Ok(Some(format!(
            "{}: \"{}\"",
            found.group(1),
            hide.hide(value)
        )))
    })?;
    if is_in_text {
        text = ANY_IN_TEXT.replace(text, |found| {
            let (signs, value) = (found.group(2), found.group(4));
            if !is_secret_json_field(found.group(3), value)? {
                return Ok(None);
            }
            let (name, value) = (found.group(1), hide.hide(value));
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

/// Maps lone UTF-16 surrogate code units, of the text itself or decoded from JSON header strings, to unused private-use
/// `char` placeholders while redaction runs. Later passes see the same single-code-point length
/// and character class as Python `str`, and `shown::show` renders each back to `\ud800`..`\udfff`.
pub(crate) struct Surrogates<'a> {
    original: &'a str,
    used_private: Option<HashSet<char>>,
    by_code: Vec<(u16, char)>,
    next_candidate: Option<u32>,
}

impl<'a> Surrogates<'a> {
    pub(crate) fn new(original: &'a str) -> Self {
        Self {
            original,
            used_private: None,
            by_code: Vec::new(),
            next_candidate: Some(0x000F_0000),
        }
    }

    pub(crate) fn placeholder(&mut self, code: u16) -> Option<char> {
        if let Some(&(_, mapped)) = self.by_code.iter().find(|&&(stored, _)| stored == code) {
            return Some(mapped);
        }
        let used = self.used_private.get_or_insert_with(|| {
            let signs = self.original.chars().chain(escaped_signs(self.original));
            signs.filter(|ch| is_placeholder_pool(*ch)).collect()
        });
        while let Some(raw) = self.next_candidate {
            self.next_candidate = next_placeholder_code(raw);
            if let Some(candidate) = char::from_u32(raw)
                && !used.contains(&candidate)
            {
                self.by_code.push((code, candidate));
                return Some(candidate);
            }
        }
        None
    }

    /// The text with a placeholder for each surrogate.
    pub(crate) fn hold(&mut self, text: &Wtf8) -> String {
        let hold = |point: CodePoint| {
            let code = || u16::try_from(point.to_u32()).ok();
            let placeholder = || self.placeholder(code()?);
            point.to_char().or_else(placeholder)
        };
        text.code_points()
            .map(hold)
            .map(|held| held.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }

    pub(crate) fn code_of(&self, ch: char) -> Option<u16> {
        if self.by_code.is_empty() {
            return None;
        }
        self.by_code
            .iter()
            .find_map(|&(code, mapped)| (mapped == ch).then_some(code))
    }

    pub(crate) fn clear(&mut self) {
        self.by_code.clear();
    }
}

/// The signs that a JSON string in the text can hold as `\uXXXX`, or as two of them. A value that is read later than the
/// first half of a pair shows them too.
fn escaped_signs(text: &str) -> impl Iterator<Item = char> {
    let unit = |at: usize| {
        let digits = text.get(at..)?.strip_prefix("\\u")?.get(..4)?;
        u16::from_str_radix(digits, 16).ok()
    };
    let places = text.match_indices("\\u");
    places.filter_map(move |(at, escape)| {
        let next = at + escape.len() + 4;
        let units = [Some(unit(at)?), unit(next)];
        char::decode_utf16(units.into_iter().flatten()).next()?.ok()
    })
}

fn is_placeholder_pool(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x000F_0000..=0x000F_FFFD | 0x0010_0000..=0x0010_FFFD | 0x0000_E000..=0x0000_F8FF
    )
}

fn next_placeholder_code(current: u32) -> Option<u32> {
    match current {
        0x000F_0000..=0x000F_FFFC | 0x0010_0000..=0x0010_FFFC | 0x0000_E000..=0x0000_F8FE => {
            Some(current + 1)
        }
        0x000F_FFFD => Some(0x0010_0000),
        0x0010_FFFD => Some(0x0000_E000),
        _ => None,
    }
}

/// The value of a JSON string, from the text between its quotes. A wrong text stays as it is.
pub(crate) fn json_value(text: &str, surrogates: Option<&mut Surrogates<'_>>) -> String {
    let Some(wtf8) = Json::parse(&format!("\"{text}\""))
        .ok()
        .and_then(|value| value.to_text())
    else {
        return text.to_owned();
    };
    match wtf8.into_string() {
        Ok(utf8) => utf8,
        Err(wtf8) => match surrogates {
            Some(surrogates) => surrogates.hold(&wtf8),
            None => wtf8.to_string_lossy().into_owned(),
        },
    }
}

/// The key of a JSON string, hidden, as a text between quotes.
fn hide_in_json(value: &str, hide: Hide<'_>) -> String {
    let quoted = Value::String(hide.hide(value)).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// Hides the value of a header in JSON, which is the second group.
pub(crate) fn hide_json_value(found: &Found<'_>, value: &str, hide: Hide<'_>) -> String {
    found.with(found.place(2), &hide_in_json(value, hide))
}
