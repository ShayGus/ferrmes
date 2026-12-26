//! A YAML flow collection can occur at any depth along the topic path.
//! Reuse its original text and change one scalar or append one new member.
//! The profile writer verifies the entire parsed document before saving.

use std::ops::Range;

use ferrmes_yaml::safe_load;
use serde_json::Value;

use super::{is_expected, parse, yaml_name};

struct Collection {
    end: usize,
    values: Vec<Range<usize>>,
}

/// Locate the value spans in a mapping or sequence. String contents and
/// nested collections do not delimit members at this level.
fn collection(text: &str) -> Option<Collection> {
    let map = match text.as_bytes().first()? {
        b'{' => true,
        b'[' => false,
        _ => return None,
    };
    let mut depth = 1usize;
    let mut quote = None;
    let mut start = 1;
    let mut values = Vec::new();
    let mut bytes = text.bytes().enumerate().skip(1).peekable();
    while let Some((offset, byte)) = bytes.next() {
        if let Some(delimiter) = quote {
            if byte == b'\\' && delimiter == b'"' {
                bytes.next()?;
            } else if byte == delimiter
                && !(delimiter == b'\'' && bytes.next_if(|(_, c)| *c == delimiter).is_some())
            {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'#' if text.as_bytes()[offset - 1].is_ascii_whitespace() => {
                bytes.find(|(_, c)| *c == b'\n')?;
            }
            b'[' | b'{' => depth += 1,
            b'}' | b']' if depth > 1 => depth -= 1,
            b':' if depth == 1 && map => start = offset + 1,
            b',' | b'}' | b']' if depth == 1 => {
                let value = &text[start..offset];
                if !value.trim().is_empty() {
                    values.push(offset - value.trim_start().len()..start + value.trim_end().len());
                }
                if byte != b',' {
                    return Some(Collection {
                        end: offset,
                        values,
                    });
                }
                start = offset + 1;
            }
            _ => (),
        }
    }
    None
}

fn rendered(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let members = map
                .iter()
                .map(|(key, value)| format!("{key}: {}", rendered(value)))
                .collect::<Vec<_>>();
            format!("{{{}}}", members.join(", "))
        }
        Value::Array(list) => {
            let members = list.iter().map(rendered).collect::<Vec<_>>();
            format!("[{}]", members.join(", "))
        }
        Value::String(value) => yaml_name(value),
        _ => value.to_string(),
    }
}

/// The only modified branch consists of mappings and sequence elements
/// down to the thread id. The new member, if any, is always appended.
fn replacement(raw: &str, old: &Value, new: &Value) -> Option<String> {
    let Some(parts) = collection(raw) else {
        return Some(rendered(new));
    };
    let (index, key, before, after) = match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let (key, value) = new
                .iter()
                .find(|(key, value)| old.get(*key) != Some(value))?;
            let index = old.keys().position(|k| k == key).unwrap_or(old.len());
            (index, format!("{key}: "), old.get(key), value)
        }
        (Value::Array(old), Value::Array(new)) => {
            let (i, value) = new
                .iter()
                .enumerate()
                .find(|(i, v)| old.get(*i) != Some(v))?;
            (i, String::new(), old.get(i), value)
        }
        _ => return None,
    };
    let mut result = raw.to_owned();
    if let Some(value) = before {
        let range = parts.values.get(index)?.clone();
        let updated = replacement(raw.get(range.clone())?, value, after)?;
        result.replace_range(range, &updated);
    } else {
        let join = if parts.values.is_empty() { "" } else { ", " };
        result.insert_str(parts.end, &format!("{join}{key}{}", rendered(after)));
    }
    Some(result)
}

fn candidate(line: &str) -> Option<&str> {
    let text = line.trim_start();
    let value = if let Some(value) = text.strip_prefix("- ") {
        value.trim_start()
    } else if text.starts_with('{') {
        text
    } else {
        let (key, tail) = text.split_once(':')?;
        if !matches!(
            key,
            "platforms" | "telegram" | "extra" | "dm_topics" | "topics"
        ) {
            return None;
        }
        tail.trim_start()
    };
    value.starts_with(['[', '{']).then_some(value)
}

pub(super) fn edit(raw: &str, expected: &Value, row: usize, topic: usize) -> Option<String> {
    let original = parse(raw).ok()?;
    let chat = format!("/platforms/telegram/extra/dm_topics/{row}");
    let topics = format!("{chat}/topics");
    let target = format!("{topics}/{topic}");
    let paths = [
        "",
        "/platforms",
        "/platforms/telegram",
        "/platforms/telegram/extra",
        "/platforms/telegram/extra/dm_topics",
        &chat,
        &topics,
        &target,
    ];
    let mut offset = 0;
    for line in raw.split_inclusive('\n') {
        offset += line.len();
        let Some(tail) = candidate(line) else {
            continue;
        };
        let start = offset - tail.len();
        let Some(span) = collection(&raw[start..]) else {
            continue;
        };
        let range = start..start + span.end + 1;
        let fragment = &raw[range.clone()];
        let Ok(old) = safe_load(fragment) else {
            continue;
        };
        let old = old.to_json();
        for path in paths {
            if original.pointer(path) != Some(&old) {
                continue;
            }
            let Some(value) = expected.pointer(path) else {
                continue;
            };
            let Some(change) = replacement(fragment, &old, value) else {
                continue;
            };
            let mut edited = raw.to_owned();
            edited.replace_range(range.clone(), &change);
            if is_expected(&edited, raw, expected) {
                return Some(edited);
            }
        }
    }
    None
}
