//! What the program `buzz` prints: JSON for a result, and a JSON or a text for a problem.

use std::path::Path;

use serde_json::{Value, json};

use super::{fact, own};
use crate::gateway::{
    commands::step::Step,
    python::{NoValue, first_letters, parse, strip},
    rules::{
        Rule,
        live::Live,
        macros::for_python,
        values::{AnyPath, HermesPath, Plain, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    fact!(
        "_bounded_cli_message",
        |call, message: String, redact_path: Option<AnyPath>| {
            short(
                message,
                redact_path.as_ref().map(|AnyPath(path)| path.as_path()),
            )
        }
    ),
    fact!(
        "_cli_error_message",
        |call, stderr: Option<String>, returncode: i64, redact_path: Option<AnyPath>| {
            problem_of(
                &stderr.unwrap_or_default(),
                returncode,
                redact_path.as_ref().map(|AnyPath(path)| path.as_path()),
            )?
        }
    ),
    fact!("_parse_send_receipt", |call, stdout: String| {
        let (id, problem) = match receipt(&stdout)? {
            Ok(id) => (Some(id), None),
            Err(problem) => (None, Some(problem)),
        };
        Tuple {
            items: (id, problem),
        }
    }),
    fact!("_json_or", |call, text: String, default: Plain| {
        Plain(value_of(&text).ok()?.unwrap_or(default.0))
    }),
    fact!("_parse_json_list", |call, stdout: String| {
        let all = value_of(&stdout).ok()??;
        Plain(Value::Array(objects(&all).cloned().collect()))
    }),
];

/// The most letters of a text of the program. It comes from outside.
const LONGEST: usize = 900;

/// A text of the program that is not too long. The folder of a file stays secret.
pub(super) fn short(mut text: String, file: Option<&Path>) -> String {
    if let Some(file) = file {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        text = text.replace(&*file.to_string_lossy(), &name);
    }
    if text.chars().count() <= LONGEST {
        return text;
    }
    format!("{}...", first_letters(&text, LONGEST - 3))
}

/// The JSON of a text. `None` is an empty text or a broken one. The error is a JSON that only Python can read.
fn value_of(text: &str) -> Result<Option<Value>, OnlyPython> {
    if text.is_empty() {
        return Ok(None);
    }
    match parse(text) {
        Ok(value) => Ok(Some(value)),
        Err(NoValue::Broken) => Ok(None),
        Err(NoValue::OnlyPython) => Err(OnlyPython),
    }
}

pub(super) struct OnlyPython;

/// `value_of` in the middle of a work, when Python cannot do all of it again.
pub(super) async fn json_or(any: &Live<'_>, text: &str, normal: Value) -> Step<Value> {
    match value_of(text) {
        Ok(value) => Ok(value.unwrap_or(normal)),
        Err(OnlyPython) => own(any, "_json_or").call("", (text, normal)).await,
    }
}

/// The objects in a list. Anything else has none.
pub(super) fn objects(value: &Value) -> impl Iterator<Item = &Value> {
    let all = value.as_array().into_iter().flatten();
    all.filter(|item| item.is_object())
}

/// `_parse_json_list(text)` as a list of Python.
pub(super) async fn list<'a>(any: &Live<'a>, text: &str) -> Step<Live<'a>> {
    own(any, "_parse_json_list").part_of("", [text]).await
}

/// The text of a problem for a person.
pub(super) fn problem_of(errors: &str, code: i64, file: Option<&Path>) -> Option<String> {
    let text = strip(errors);
    let value = value_of(text).ok()?.unwrap_or_default();
    let word = |name| value.get(name).and_then(Value::as_str).map(strip);
    let word = |name| word(name).filter(|word| !word.is_empty());
    let text = match word("message") {
        Some(detail) => format!(
            "{}: {detail} (exit {code})",
            word("error").unwrap_or("error")
        ),
        None if text.is_empty() => format!("buzz CLI failed with exit code {code}"),
        None => text.to_owned(),
    };
    Some(short(text, file))
}

/// `problem_of` in the middle of a work.
pub(super) async fn problem(
    any: &Live<'_>,
    errors: &str,
    code: i64,
    file: Option<&Path>,
) -> Step<String> {
    if let Some(text) = problem_of(errors, code, file) {
        return Ok(text);
    }
    let file = file.map(|path| HermesPath {
        path: path.to_owned(),
    });
    let named = json!({"redact_path": file});
    own(any, "_cli_error_message")
        .call_named("", (errors, code), named)
        .await
}

/// The id of a new message, or why there is none.
pub(super) fn receipt(text: &str) -> Option<Result<String, String>> {
    let value = value_of(text).ok()?.unwrap_or_default();
    let wrong = || Some(Err("invalid CLI response".to_owned()));
    if !value.is_object() {
        return wrong();
    }
    let word = |name| value.get(name).and_then(Value::as_str).map(strip);
    let word = |name| word(name).filter(|word| !word.is_empty());
    match value.get("accepted") {
        Some(Value::Bool(false)) => {
            let detail = word("message").unwrap_or("message was not accepted");
            Some(Err(short(detail.to_owned(), None)))
        }
        Some(Value::Bool(true)) => match word("event_id") {
            Some(id) => Some(Ok(id.to_owned())),
            None => wrong(),
        },
        _ => wrong(),
    }
}

/// `receipt` in the middle of a work.
pub(super) async fn receipt_of(any: &Live<'_>, text: &str) -> Step<Result<String, String>> {
    if let Some(receipt) = receipt(text) {
        return Ok(receipt);
    }
    let answer = own(any, "_parse_send_receipt").call("", [text]).await?;
    let Tuple {
        items: (id, problem),
    }: Tuple<(Option<String>, Option<String>)> = answer;
    id.map(Ok).or(problem.map(Err)).ok_or_else(for_python)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_has_the_words_of_the_program() {
        let text = |errors| problem_of(errors, 2, None);
        let json = r#"{"error": "auth", "message": " no key "}"#;
        assert_eq!(text(json).as_deref(), Some("auth: no key (exit 2)"));
        assert_eq!(
            text(" ").as_deref(),
            Some("buzz CLI failed with exit code 2")
        );
        assert_eq!(text("a\n").as_deref(), Some("a"));
        let long = text(&"x".repeat(901)).unwrap_or_default();
        assert!(long.len() == 900 && long.ends_with("..."));
    }

    #[test]
    fn a_receipt_needs_an_id() {
        let id = |text| receipt(text).and_then(Result::ok);
        assert_eq!(
            id(r#"{"accepted": true, "event_id": " a "}"#).as_deref(),
            Some("a")
        );
        assert_eq!(id(r#"{"accepted": true}"#), None);
        let no = receipt(r#"{"accepted": false, "message": ""}"#);
        assert_eq!(no, Some(Err("message was not accepted".to_owned())));
    }
}
