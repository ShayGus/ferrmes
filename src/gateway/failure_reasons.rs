//! Whether a turn that failed can work at the next try.
//!
//! The rules and their order are from `bots/failure_reasons.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::{is_python_truthy, text::strip};

/// Words in an error, and whether the same turn can work after it. The first rule that fits counts: a server that
/// refuses a key can also write about money.
static RULES: LazyLock<Vec<(Regex, bool)>> = LazyLock::new(|| {
    const STATUS: &str = r"(?:error code:?\s*|status(?:\s*code)?:?\s*|http\s*)";
    let rules = [
        // The keys of another profile could not be read.
        (
            r"could not read this profile's [^(]+\(an internal profile-scoping bug|served_profile_child_env\(inherit_credentials=true\)"
                .to_owned(),
            false,
        ),
        (
            format!(r"authentication_error|invalid api key|{STATUS}(?:401|403)\b"),
            false,
        ),
        (format!(r"{STATUS}402\b|out of funds|quota|balance"), false),
        (format!(r"{STATUS}429\b|rate.?limit"), true),
        (
            format!(r"{STATUS}5\d{{2}}\b|server[ _]?error|overloaded"),
            true,
        ),
        (
            "context length|context_overflow|maximum context".to_owned(),
            true,
        ),
    ];
    let rules = rules.into_iter().filter_map(|(words, can_work)| {
        Some((Regex::new(&format!("(?i){words}")).ok()?, can_work))
    });
    rules.collect()
});

/// Whether the same turn should run again, from what it ended with (`result_retry_action`).
pub(super) fn can_work_again(result: &Map<String, Value>) -> bool {
    if !result.get("failed").is_some_and(is_python_truthy) {
        return false;
    }
    let texts = ["error", "failure_reason"].map(|name| result.get(name).and_then(Value::as_str));
    let texts = texts.into_iter().flatten().map(strip);
    let text = texts.filter(|text| !text.is_empty()).collect::<Vec<_>>();
    let text = text.join("\n");
    let rule = RULES.iter().find(|(words, _)| words.is_match(&text));
    rule.is_some_and(|(_, can_work)| *can_work)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn can(result: &Value) -> bool {
        can_work_again(result.as_object().unwrap())
    }

    /// Cases of `tests/bots/test_bot_failure_reasons.py` of Hermes.
    #[test]
    fn a_turn_runs_again_only_after_a_failure_that_can_pass() {
        assert_eq!(RULES.len(), 6);
        let failed = |error: &str| can(&json!({"failed": true, "error": error}));
        for error in [
            "Error code: 429 - too many requests",
            "HTTP 503",
            "status code: 502",
            "Rate limit reached",
            "overloaded_error",
            "maximum context length exceeded",
        ] {
            assert!(failed(error), "{error}");
        }
        for error in [
            "",
            "Error code: 401 - invalid, blocked or out of funds",
            "Error code: 402 after HTTP 429",
            "insufficient balance",
            "model foo not found",
            "No LLM provider configured",
        ] {
            assert!(!failed(error), "{error}");
        }
        assert!(can(&json!({
            "failed": true, "error": "The model cannot take this.", "failure_reason": "context_overflow",
        })));
        assert!(!can(&json!({"failed": false, "error": "HTTP 429"})));
        assert!(!can(&json!({"final_response": "HTTP 429"})));
    }
}
