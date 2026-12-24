//! The checks of the values of a room: names, numbers, and the size of a value as JSON.

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::{Dictionary, is_dictionary},
    },
    python::{is_exact, json_compact_line, json_dumps_compact, sorted, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set},
    },
};

const DUMP: &str = "json:dumps";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_rooms_common:identifier",
        |call, value: Value, label: String, error: Value, max_chars: usize, invalid: Value| async {
            let check = Check(class_of(&error));
            let Some(text) = value.as_str() else {
                return Err(check.fail(format!("{label} must be a string")));
            };
            let text = strip(text);
            let has_form = match Live::optional(call, "pattern") {
                _ if text.is_empty() || text.chars().count() > max_chars => false,
                Some(form) => form.make("fullmatch", [text]).await?.is_some(),
                None => true,
            };
            if has_form {
                return Ok(text.to_owned());
            }
            let invalid = invalid.as_str().filter(|text| !text.is_empty());
            let invalid = invalid.map_or_else(|| format!("invalid {label}"), str::to_owned);
            Err(check.fail(invalid))
        }
    )
    .keeps(&["pattern"]),
    flow!(
        "gateway.hosted_rooms_common:bounded_int",
        |_call, value: Value, error: Value, message: String, low: i64, high: Option<i64>| async {
            Check(class_of(&error)).number(&value, &message, low, high)
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:exact_fields",
        |_call,
         value: Value,
         label: String,
         required: Set<String>,
         optional: Set<String>,
         error: Value,
         not_object: Option<String>,
         missing_fmt: String,
         unknown_fmt: String| async {
            let check = Check(class_of(&error));
            let fill = |form: &str, names: &[&str]| {
                let text = form.replace("{label}", &label);
                text.replace("{fields}", &names.join(", "))
            };
            let not_object = not_object.filter(|text| !text.is_empty());
            let not_object = not_object.unwrap_or_else(|| format!("{label} must be an object"));
            let Some(value) = Dictionary::of(&value) else {
                return Err(check.fail(not_object));
            };
            let required: Vec<_> = required.items.iter().map(String::as_str).collect();
            let optional: Vec<_> = optional.items.iter().map(String::as_str).collect();
            match wrong_fields(&value, &required, &optional) {
                Some(Wrong::Missing(names)) => Err(check.fail(fill(&missing_fmt, &names))),
                Some(Wrong::Unknown(names)) => {
                    let names: Vec<_> = names.iter().map(String::as_str).collect();
                    Err(check.fail(fill(&unknown_fmt, &names)))
                }
                None => Ok(Object::argument("value")),
            }
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:text",
        |_call, value: Value, error: Value, label: String, max_bytes: usize, strip: bool| async {
            Check(class_of(&error))
                .text(&value, &label, max_bytes, strip)
                .map(str::to_owned)
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:compact_json",
        |call, value: Value, ensure_ascii: bool| async {
            let near = Live::name(call, DUMP);
            compact(&near, &value, &argument("value"), ensure_ascii).await
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:canonical_json",
        |call, value: Value, error: Value, label: String, max_bytes: usize, ensure_ascii: bool| async {
            let near = Live::name(call, DUMP);
            let value = Given {
                value: &value,
                object: argument("value"),
            };
            Check(class_of(&error))
                .json(&near, value, &label, max_bytes, ensure_ascii)
                .await
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:utf8_len",
        |_call, parts: crate::gateway::rules::values::Items<String>| async {
            Ok(parts.0.iter().map(String::len).sum::<usize>())
        }
    ),
    flow!(
        "gateway.hosted_rooms_common:clock",
        |call, now: Value| async { clock(&Live::name(call, "time:time"), &now).await }
    ),
];

/// The name of a class that came as an argument.
fn class_of(class: &Value) -> &str {
    class["$class"].as_str().unwrap_or("builtins:ValueError")
}

/// The given time, or the time of now.
pub(super) async fn clock(near: &Live<'_>, now: &Value) -> Done<f64> {
    if now.is_null() {
        near.function("time:time", ()).await
    } else {
        near.function("builtins:float", [now]).await
    }
}

/// `json.dumps(value, sort_keys=True, separators=(",", ":"))`. Python writes a value that JSON does not have, and it
/// has the right error for it.
pub(super) async fn compact(
    near: &Live<'_>,
    value: &Value,
    object: &Value,
    is_ascii: bool,
) -> Done<String> {
    if is_plain(value) {
        let value = sorted(value.clone());
        let text = if is_ascii {
            json_dumps_compact(&value).ok()
        } else {
            let line = json_compact_line(&value).ok();
            line.and_then(|line| String::from_utf8(line).ok())
        };
        if let Some(text) = text {
            return Ok(text);
        }
    }
    let named = json!({
        "ensure_ascii": is_ascii,
        "sort_keys": true,
        "separators": crate::gateway::rules::values::Tuple { items: (",", ":") },
    });
    near.other(DUMP).call_named("", [object], named).await
}

/// Whether the value came from Python without a loss.
fn is_plain(value: &Value) -> bool {
    fn has_only_text_keys(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().all(has_only_text_keys),
            Value::Object(map) => map
                .iter()
                .all(|(key, value)| !key.starts_with('$') && has_only_text_keys(value)),
            _ => true,
        }
    }
    has_only_text_keys(value) && is_exact(value)
}

/// A value, and the way to the same object in Python.
pub(super) struct Given<'b> {
    pub(super) value: &'b Value,
    pub(super) object: Value,
}

/// The object of an argument.
pub(super) fn argument(name: &str) -> Value {
    json!(Object::argument(name))
}

/// The keys that a dictionary has too few or too many.
pub(super) enum Wrong<'b> {
    Missing(Vec<&'b str>),
    Unknown(Vec<String>),
}

pub(super) fn wrong_fields<'b>(
    value: &Dictionary,
    required: &[&'b str],
    optional: &[&str],
) -> Option<Wrong<'b>> {
    let mut missing: Vec<_> = required
        .iter()
        .copied()
        .filter(|name| !value.has(name))
        .collect();
    if !missing.is_empty() {
        missing.sort_unstable();
        return Some(Wrong::Missing(missing));
    }
    let unknown = strange_fields(value, &[required, optional].concat());
    (!unknown.is_empty()).then_some(Wrong::Unknown(unknown))
}

/// The keys of a dictionary that are not in the list, in the order of the alphabet.
pub(super) fn strange_fields(value: &Dictionary, known: &[&str]) -> Vec<String> {
    let is_known = |key: &Value| known.iter().any(|name| key == *name);
    let strange = value.0.iter().filter(|(key, _)| !is_known(key));
    let mut strange: Vec<_> = strange.map(|(key, _)| str_of(key)).collect();
    strange.sort_unstable();
    strange
}

/// The signs of a name of a room, of a member and of an event.
pub(super) fn is_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|sign| sign.is_ascii_alphanumeric() || b"._:-".contains(&sign))
}

/// The checks of a file, with the class of its errors.
#[derive(Clone, Copy)]
pub(super) struct Check<'b>(pub(super) &'b str);

impl Check<'_> {
    pub(super) fn fail(self, text: impl Into<String>) -> HermesError {
        HermesError::new(self.0, text.into())
    }

    /// A name, without the spaces around it.
    pub(super) fn name(self, value: &Value, label: &str, most: usize) -> Done<String> {
        self.formed(value, label, most, is_name, &format!("invalid {label}"))
    }

    /// A text with a form.
    pub(super) fn formed(
        self,
        value: &Value,
        label: &str,
        most: usize,
        is_right: impl Fn(&str) -> bool,
        invalid: &str,
    ) -> Done<String> {
        let Some(text) = value.as_str() else {
            return Err(self.fail(format!("{label} must be a string")));
        };
        let text = strip(text);
        if text.is_empty() || text.chars().count() > most || !is_right(text) {
            return Err(self.fail(invalid));
        }
        Ok(text.to_owned())
    }

    /// A whole number between two others.
    pub(super) fn number(
        self,
        value: &Value,
        message: &str,
        low: i64,
        high: Option<i64>,
    ) -> Done<i64> {
        let number = value.as_i64().filter(|number| *number >= low);
        let number = number.filter(|number| high.is_none_or(|high| *number <= high));
        number.ok_or_else(|| self.fail(message))
    }

    /// A text with something in it, and not too long.
    pub(super) fn text<'v>(
        self,
        value: &'v Value,
        label: &str,
        most: usize,
        is_stripped: bool,
    ) -> Done<&'v str> {
        let Some(text) = value.as_str() else {
            return Err(self.fail(format!("{label} must be a string")));
        };
        let short = strip(text);
        if short.is_empty() {
            return Err(self.fail(format!("{label} must not be empty")));
        }
        let text = if is_stripped { short } else { text };
        if text.len() > most {
            return Err(self.fail(format!("{label} is too large")));
        }
        Ok(text)
    }

    /// The value as JSON, when it is not too long.
    pub(super) async fn json(
        self,
        near: &Live<'_>,
        given: Given<'_>,
        label: &str,
        most: usize,
        is_ascii: bool,
    ) -> Done<String> {
        let text = compact(near, given.value, &given.object, is_ascii).await;
        let text = match text {
            Err(error) => {
                let classes = [
                    "builtins:TypeError",
                    "builtins:ValueError",
                    "builtins:RecursionError",
                ];
                return Err(if is_a(near, &error, &classes).await? {
                    self.fail(format!("{label} must be JSON-serializable"))
                        .because(&error)
                } else {
                    error
                });
            }
            Ok(text) => text,
        };
        if text.len() > most {
            return Err(self.fail(format!("{label} is too large")));
        }
        Ok(text)
    }

    /// A dictionary with these keys and no others.
    pub(super) fn fields(
        self,
        value: &Value,
        label: &str,
        required: &[&str],
        optional: &[&str],
    ) -> Done<Dictionary> {
        let Some(value) = Dictionary::of(value).filter(|_| is_dictionary(value)) else {
            return Err(self.fail(format!("{label} must be an object")));
        };
        match wrong_fields(&value, required, optional) {
            Some(Wrong::Missing(names)) => {
                let names = names.join(", ");
                Err(self.fail(format!("{label} is missing fields: {names}")))
            }
            Some(Wrong::Unknown(names)) => {
                let names = names.join(", ");
                Err(self.fail(format!("{label} has unknown fields: {names}")))
            }
            None => Ok(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECK: Check<'_> = Check("builtins:ValueError");

    #[test]
    fn a_name_starts_with_a_letter_or_a_digit() {
        assert_eq!(
            CHECK.name(&json!(" room-1 "), "room_id", 8).unwrap(),
            "room-1"
        );
        for wrong in [
            json!(""),
            json!("-a"),
            json!("a b"),
            json!("too-long-name"),
            json!(1),
        ] {
            CHECK.name(&wrong, "room_id", 8).unwrap_err();
        }
    }

    #[test]
    fn true_is_not_a_number() {
        assert_eq!(CHECK.number(&json!(3), "no", 1, Some(3)).unwrap(), 3);
        for wrong in [json!(true), json!(0), json!(4), json!(1.0), json!("2")] {
            CHECK.number(&wrong, "no", 1, Some(3)).unwrap_err();
        }
    }

    #[test]
    fn the_error_names_the_keys_in_order() {
        let value = json!({"b": 1, "z": 2, "y": 3});
        let error = CHECK.fields(&value, "it", &["b", "c", "a"], &[]);
        assert_eq!(error.unwrap_err().text(), "it is missing fields: a, c");
        let error = CHECK.fields(&value, "it", &["b"], &[]).unwrap_err();
        assert_eq!(error.text(), "it has unknown fields: y, z");
        CHECK.fields(&value, "it", &["b"], &["y", "z"]).unwrap();
    }

    #[test]
    fn a_value_with_other_keys_is_for_python() {
        assert!(is_plain(&json!({"a": [1, {"b": "ä"}]})));
        assert!(!is_plain(&json!({"a": {"$float": "nan"}})));
    }
}
