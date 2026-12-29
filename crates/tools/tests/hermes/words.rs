//! The words that `test-kit/tools_rounds_oracle.py` knows in the texts of a case.

use std::error::Error;

use regex::{Captures, Regex};
use serde_json::Value;

/// The value with the text of each word, and with N letters x for `%x<N>;`.
pub fn filled(value: &Value, words: &[(&str, &str)]) -> Result<Value, Box<dyn Error>> {
    Ok(match value {
        Value::Object(map) => {
            let parts = map
                .iter()
                .map(|(key, item)| Ok((key.clone(), filled(item, words)?)));
            Value::Object(parts.collect::<Result<_, Box<dyn Error>>>()?)
        }
        Value::Array(items) => {
            let items = items.iter().map(|item| filled(item, words));
            Value::Array(items.collect::<Result<_, _>>()?)
        }
        Value::String(text) => {
            let mut text = text.clone();
            if text.contains("%x") {
                let letters = |found: &Captures<'_>| "x".repeat(found[1].parse().unwrap_or(0));
                text = Regex::new(r"%x(\d+);")?
                    .replace_all(&text, letters)
                    .into_owned();
            }
            for (word, meaning) in words {
                text = text.replace(word, meaning);
            }
            Value::String(text)
        }
        _ => value.clone(),
    })
}

/// The answer with the word for each long row of the letter x.
pub fn shortened(value: &Value) -> Result<Value, Box<dyn Error>> {
    let text = value.to_string();
    let text = Regex::new("x{100,}")?.replace_all(&text, |found: &Captures<'_>| {
        format!("%x{};", found[0].len())
    });
    Ok(serde_json::from_str(&text)?)
}
