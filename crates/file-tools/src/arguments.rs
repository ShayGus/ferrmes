//! The arguments of a call as Python has them.

use std::collections::HashMap;

use ferrmes_tools::ToolContext;
use ferrmes_tools::json_fmt::json_to_value;
use ferrmes_types::{Json, float_repr};
use serde_json::{Map, Value};

use crate::python::{self, number_of_digits, of_python, repr_of, strip};

/// The arguments of a call. Each text in them is one of [`crate::python::decode`].
pub(crate) struct Arguments {
    /// A number of `exact` has another one of its type here, which is true in Python too.
    values: Map<String, Value>,
    /// The numbers that a [`Value`] cannot hold: `NaN`, the infinities and whole numbers with more than 64 bits.
    exact: HashMap<String, Json>,
}

impl Arguments {
    /// `values` is what the handler of the tool got.
    pub(crate) fn new(values: Map<String, Value>, ctx: &ToolContext) -> Self {
        let mut exact = HashMap::new();
        let values = values
            .into_iter()
            .map(|(name, value)| {
                let written = ctx.exact_arg(&name, &value).cloned();
                let json = written.unwrap_or_else(|| value.into());
                let value = in_place_of(&json).map_or_else(
                    || value_of(&json),
                    |other| {
                        exact.insert(name.clone(), json.clone());
                        other
                    },
                );
                (name, value)
            })
            .collect();
        Self { values, exact }
    }

    pub(crate) fn as_map(&self) -> &Map<String, Value> {
        &self.values
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(Value::as_str)
    }

    /// `int(value)`. A number that has no place in 64 bits is the largest or the smallest one that has. Nothing where Python
    /// has a `TypeError` or a `ValueError`.
    ///
    /// # Errors
    ///
    /// The text of the `OverflowError`, which Hermes does not expect.
    pub(crate) fn whole_number(&self, name: &str) -> Result<Option<i64>, String> {
        let is_infinite = |json: &Json| json.to_f64().is_some_and(f64::is_infinite);
        match self.exact.get(name) {
            Some(json) if is_infinite(json) => {
                Err("cannot convert float infinity to integer".to_owned())
            }
            Some(json) if json.to_f64().is_some() => Ok(None),
            Some(json) if json.as_str().starts_with('-') => Ok(Some(i64::MIN)),
            Some(_) => Ok(Some(i64::MAX)),
            None => Ok(self.get(name).and_then(python::whole_number)),
        }
    }

    /// The digits of `int(value)` if the number is larger than 64 bits can hold.
    pub(crate) fn digits_of_large(&self, name: &str) -> Option<String> {
        let digits = match (self.exact.get(name), self.get(name)?) {
            (Some(json), _) if json.to_f64().is_none() => json.as_str().to_owned(),
            (None, Value::Number(number)) if number.is_f64() => {
                format!("{:.0}", number.as_f64()?)
            }
            (None, Value::Number(number)) => number.to_string(),
            (None, Value::String(text)) => {
                let digits = strip(text).trim_start_matches('+').replace('_', "");
                number_of_digits(&digits).ok()??
            }
            _ => return None,
        };
        (!digits.starts_with('-') && digits.parse::<i64>().is_err()).then_some(digits)
    }

    /// `str(value)` of a number, if `value > 0`.
    pub(crate) fn positive_number(&self, name: &str) -> Option<String> {
        if let Some(json) = self.exact.get(name) {
            let is_positive = json
                .to_f64()
                .map_or(!json.as_str().starts_with('-'), |number| number > 0.0);
            return is_positive.then(|| repr_of_number(json));
        }
        match self.get(name)? {
            Value::Bool(true) => Some("True".to_owned()),
            number @ Value::Number(value) if value.as_f64() > Some(0.0) => Some(repr_of(number)),
            _ => None,
        }
    }

    /// `repr(value)`
    pub(crate) fn repr(&self, name: &str) -> Option<String> {
        self.exact
            .get(name)
            .map(repr_of_number)
            .or_else(|| self.get(name).map(repr_of))
    }
}

/// `repr` of one of the numbers of [`Arguments::exact`].
fn repr_of_number(json: &Json) -> String {
    json.to_f64()
        .map_or_else(|| json.as_str().to_owned(), float_repr)
}

/// Another number of the same type, if a [`Value`] cannot hold this one.
fn in_place_of(json: &Json) -> Option<Value> {
    let text = json.as_str();
    if let Some(number) = json.to_f64() {
        return (!number.is_finite()).then(|| 0.5.into());
    }
    let is_whole = text.starts_with(|ch: char| ch == '-' || ch.is_ascii_digit());
    (is_whole && text.parse::<i64>().is_err() && text.parse::<u64>().is_err()).then(|| 1.into())
}

/// The value with its texts in the form of this crate.
fn value_of(json: &Json) -> Value {
    if let Some(text) = json.to_text() {
        return Value::String(of_python(&text));
    }
    json.to_items().map_or_else(
        || json_to_value(json),
        |items| items.iter().map(value_of).collect(),
    )
}
