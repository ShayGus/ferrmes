//! Whether a tool failed, and the short reason that the person sees: `_detect_tool_failure`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{Show, parsed, shorten};
use crate::{
    loose::to_text,
    python::{first_letters, pattern, strip},
    rules::values::is_true,
    skins::texts,
    step::Step,
};

const REASON: i64 = 48;
/// A computer that does not answer needs the whole reason and what to do.
const LONG_REASON: i64 = 200;

static ERROR_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?i)"(?:error|failed)""#));
static NO_ERROR: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?i)^\s*:\s*(?:null|false|0|""|\[\]|\{\})\s*(?:[,}\]]|$)"#));

/// The reason in brackets, or `None` when the tool did its work.
pub(super) async fn reason(show: &Show<'_>, tool: &str, result: &Value) -> Step<Option<String>> {
    if result.is_null() {
        return Ok(None);
    }
    let text = result.as_str();
    let data = match text {
        Some(text) if is_written(show, tool, text).await? => return Ok(None),
        Some(text) => parsed(&show.near, text)
            .await?
            .and_then(|data| texts(&data)),
        None => texts(result),
    };
    let Some(data) = data else {
        // A result with a picture is a success. A failure is always a text.
        return match text {
            _ if tool == "terminal" => Ok(None),
            Some(text) if has_error(text) => {
                show.t("display.failure.generic", json!({})).await.map(Some)
            }
            _ => Ok(None),
        };
    };
    // Hermes refused to do the same thing again. The tool did not fail.
    if data.get("guardrail_refusal") == Some(&Value::Bool(true)) {
        return Ok(None);
    }
    let get = |key: &str| data.get(key).filter(|value| is_true(value));
    let brackets = |text: &str| Ok(Some(format!(" [{text}]")));
    if let Some(sentence) = get("user_summary") {
        return brackets(&shorten(&to_text(sentence), LONG_REASON));
    }
    if tool == "terminal" {
        let Some(code) = data.get("exit_code").filter(|code| !code.is_null()) else {
            return Ok(None);
        };
        if code.as_f64() == Some(0.0) || *code == Value::Bool(false) {
            return Ok(None);
        }
        if data.get("status").and_then(Value::as_str) == Some("degraded") {
            return brackets(&shorten(&degraded(show, &data).await?, LONG_REASON));
        }
        return match get("error") {
            Some(error) => brackets(&trimmed(show, &to_text(error)).await?),
            None => show
                .t("display.failure.exit_code", json!({"code": code}))
                .await
                .map(Some),
        };
    }
    let has_failed = data.get("success") == Some(&Value::Bool(false));
    let error = data
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if tool == "memory" && has_failed && error.contains("exceed the limit") {
        return show
            .t("display.failure.memory_full", json!({}))
            .await
            .map(Some);
    }
    if let Some(error) = get("error").or_else(|| get("message"))
        && (has_failed || data.contains_key("error"))
    {
        return brackets(&trimmed(show, &to_text(error)).await?);
    }
    match of_form(&data) {
        Some(error) => brackets(&trimmed(show, &error).await?),
        None => Ok(None),
    }
}

/// Whether the result of a tool that writes a file proves that the file is there.
async fn is_written(show: &Show<'_>, tool: &str, result: &str) -> Step<bool> {
    if !matches!(tool, "write_file" | "patch") {
        return Ok(false);
    }
    let data = parsed(&show.near, strip(result)).await?;
    let Some(data) = data.and_then(|data| texts(&data)) else {
        return Ok(false);
    };
    let is_wrong = data.get("error").is_some_and(is_true);
    Ok(!is_wrong
        && match tool {
            "write_file" => data.contains_key("bytes_written"),
            _ => data.get("success") == Some(&Value::Bool(true)),
        })
}

/// Whether there is an `"error"` with a value in the first letters of a result.
fn has_error(result: &str) -> bool {
    let head = first_letters(result, 600);
    let start = first_letters(result, 500).len();
    let found = ERROR_NAME
        .find_iter(head)
        .any(|name| name.start() < start && !NO_ERROR.is_match(&head[name.end()..]));
    found || result.starts_with("Error")
}

/// The error of a result that failed by its form: its state says so, or each thing in it has an error.
fn of_form(data: &Map<String, Value>) -> Option<String> {
    let state = data.get("status").map(to_text).unwrap_or_default();
    if matches!(state.to_lowercase().as_str(), "failed" | "error") {
        return Some(state);
    }
    let items = data.get("results")?.as_array()?;
    let errors: Option<Vec<Value>> = items
        .iter()
        .map(|item| Some(texts(item)?.get("error").cloned().unwrap_or_default()))
        .collect();
    let errors = errors.filter(|errors| errors.iter().all(is_true))?;
    let first = errors.first()?;
    let message = texts(first).and_then(|error| error.get("message").cloned());
    Some(to_text(
        &message.filter(is_true).unwrap_or_else(|| first.clone()),
    ))
}

/// The reason of a computer that does not answer, and what to do about it.
async fn degraded(show: &Show<'_>, data: &Map<String, Value>) -> Step<String> {
    let get = |key: &str| data.get(key).filter(|value| is_true(value)).map(to_text);
    let reason = match get("reason").or_else(|| get("error")) {
        Some(reason) => reason,
        None => {
            let key = "display.failure.terminal_backend_unavailable";
            show.t(key, json!({})).await?
        }
    };
    let reason = strip(&reason);
    Ok(match get("retry_hint").as_deref().map(strip) {
        Some(hint) if !hint.is_empty() => format!("{reason} — {hint}"),
        _ => reason.into(),
    })
}

/// A short error. Of the path of a missing file it keeps only the name.
async fn trimmed(show: &Show<'_>, error: &str) -> Step<String> {
    let error = strip(error);
    let file = error
        .split_once("File not found:")
        .map(|(_, file)| strip(file));
    let name = file.and_then(|file| file.rsplit_once('/'));
    let error = match name {
        Some((_, name)) => {
            show.t("display.failure.file_not_found", json!({"name": name}))
                .await?
        }
        None => error.into(),
    };
    Ok(shorten(&error, REASON))
}
