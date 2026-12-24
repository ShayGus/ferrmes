//! A record of Hermes that Rust reads as a whole and writes back field by field.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use crate::{
    python::whole_number,
    rules::{HermesError, live::Live, values::Record},
    step::Step,
};

/// The state of a goal, of a loop or of a heartbeat, which stays in its manager.
pub struct Held<'a, T> {
    pub live: Live<'a>,
    before: Map<String, Value>,
    pub now: T,
}

impl<'a, T: Serialize + DeserializeOwned> Held<'a, T> {
    pub async fn read(live: Live<'a>) -> Step<Self> {
        let now = fields(&live).await?;
        let now: T = serde_json::from_value(now).map_err(|error| wrong(&error))?;
        let before = known(&now);
        Ok(Self { live, before, now })
    }

    /// The record in a field of a manager.
    pub async fn of(owner: &Live<'a>, field: &str) -> Step<Option<Self>> {
        match owner.child(field).await? {
            Some(live) => Self::read(live).await.map(Some),
            None => Ok(None),
        }
    }

    /// Writes the fields that Rust changed.
    pub async fn write(&mut self) -> Step<()> {
        for (name, value) in known(&self.now) {
            if self.before.get(&name) != Some(&value) {
                self.live.set(&name, &value).await?;
                self.before.insert(name, value);
            }
        }
        Ok(())
    }
}

fn known(now: &impl Serialize) -> Map<String, Value> {
    match json!(now) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

fn wrong(error: &serde_json::Error) -> HermesError {
    HermesError::new("builtins:TypeError", error.to_string())
}

/// The fields of a record as Python has them.
pub async fn fields(live: &Live<'_>) -> Step<Value> {
    let record: Record<Value> = live.field("").await?;
    Ok(record.fields)
}

/// `asdict(record)`: also each record in it is a dictionary.
pub fn as_dict(value: Value) -> Value {
    match value {
        Value::Object(mut fields) if fields.contains_key("$") && fields.contains_key("f") => {
            as_dict(fields.remove("f").unwrap_or_default())
        }
        Value::Object(fields) => fields
            .into_iter()
            .map(|(name, value)| (name, as_dict(value)))
            .collect(),
        Value::Array(items) => items.into_iter().map(as_dict).collect(),
        value => value,
    }
}

/// `int(value or 0)`.
pub fn int(value: Option<&Value>) -> Step<i64> {
    let Some(value) = value.filter(|value| crate::rules::values::is_true(value)) else {
        return Ok(0);
    };
    whole_number(value).ok_or_else(|| {
        let text = format!(
            "invalid literal for int() with base 10: {}",
            crate::python::repr(value)
        );
        HermesError::new("builtins:ValueError", text)
    })
}

/// `float(value or 0)`.
pub fn float(value: Option<&Value>) -> Step<f64> {
    let Some(value) = value.filter(|value| crate::rules::values::is_true(value)) else {
        return Ok(0.0);
    };
    crate::python::number(value).ok_or_else(|| {
        let text = format!(
            "could not convert string to float: {}",
            crate::python::repr(value)
        );
        HermesError::new("builtins:ValueError", text)
    })
}

/// `template.format(name=value)`. Each value goes in once, so a `{name}` in a value stays as it is.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        text.push_str(before);
        let known = values.iter().find_map(|(name, value)| {
            let after = after.strip_prefix(name)?.strip_prefix('}')?;
            Some((after, value))
        });
        match known {
            Some((after, value)) => {
                text.push_str(value);
                rest = after;
            }
            None => {
                text.push('{');
                rest = after;
            }
        }
    }
    text.push_str(rest);
    text
}

/// The first letters of a text, as `text[:count]`, and the last ones, as `text[-count:]`.
pub fn ends(text: &str, count: usize) -> (&str, &str) {
    let first = crate::python::first_letters(text, count);
    let last = text.char_indices().rev().nth(count.saturating_sub(1));
    (first, last.map_or(text, |(place, _)| &text[place..]))
}

/// An `s` for more than one thing.
pub fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}
