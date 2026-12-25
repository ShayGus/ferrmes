//! Patterns that a plugin adds.

use std::{borrow::Cow, sync::Arc};

use super::{Prefixes, end_of_class, start_of};
use crate::{
    pattern::{Flags, Pattern},
    python::{is_space, repr},
};

/// The name of the logger in Hermes.
const LOG: &str = "agent.redact";

/// Adds the patterns of a plugin that can be used, and gives their number. The texts of the log are from Hermes.
pub(crate) fn add(prefixes: &mut Arc<Prefixes>, source: &str, patterns: &[&str]) -> usize {
    let mut accepted: Vec<Cow<'static, str>> = Vec::new();
    for pattern in patterns {
        let pattern = pattern.trim_matches(is_space);
        if pattern.is_empty() {
            tracing::warn!(target: LOG, "{source}: skipping empty/non-string redaction pattern");
            continue;
        }
        if let Err(error) = Pattern::new(pattern, Flags::NONE).and_then(|pattern| pattern.check()) {
            let pattern = repr(pattern);
            tracing::warn!(
                target: LOG,
                "{source}: skipping invalid redaction pattern {pattern} ({error})"
            );
            continue;
        }
        if let Some(reason) = refusal(pattern) {
            let pattern = repr(pattern);
            tracing::warn!(target: LOG, "{source}: skipping redaction pattern {pattern} — {reason}");
            continue;
        }
        let mut known = prefixes.patterns.iter().chain(&accepted);
        if known.any(|known| known == pattern) {
            let pattern = repr(pattern);
            tracing::debug!(target: LOG, "{source}: redaction pattern {pattern} already registered");
            continue;
        }
        accepted.push(Cow::from(pattern.to_owned()));
    }
    if accepted.is_empty() {
        return 0;
    }
    let count = accepted.len();
    let all = prefixes.patterns.iter().cloned().chain(accepted).collect();
    // Two good patterns can be wrong together, for example with the same name for a group.
    match Prefixes::new(all).and_then(|new| new.check().map(|()| new)) {
        Ok(new) => *prefixes = Arc::new(new),
        Err(error) => {
            tracing::warn!(target: LOG, "{source}: skipping redaction patterns ({error})");
            return 0;
        }
    }
    tracing::info!(target: LOG, "{source}: registered {count} redaction pattern(s)");
    count
}

/// Why a pattern would make the search wrong or slow.
fn refusal(pattern: &str) -> Option<&'static str> {
    let shape = Shape::of(pattern.as_bytes());
    if shape.has_open_choice {
        Some(
            "top-level alternation escapes the literal-prefix guarantee (in 'ab|.*' the prefix binds only the first \
             branch); wrap alternation in a group after the prefix, e.g. 'ab(?:x|y)'",
        )
    } else if shape.has_nested_repetition {
        Some(
            "nested unbounded quantifiers (e.g. '(a+)+') can backtrack catastrophically, and registered patterns run \
             on every log line and tool output",
        )
    } else if start_of(pattern).chars().count() < 2 {
        Some(
            "must start with at least 2 literal characters (needed for the pre-screen substring gate)",
        )
    } else {
        None
    }
}

#[derive(Default)]
struct Shape {
    /// A `|` outside of all groups.
    has_open_choice: bool,
    /// A repetition without an end in another one.
    has_nested_repetition: bool,
}

impl Shape {
    fn of(pattern: &[u8]) -> Self {
        let mut shape = Self::default();
        // For each open group, if it has a repetition without an end.
        let mut groups = vec![false];
        let mut at = 0;
        while at < pattern.len() {
            let mut repeats = false;
            match pattern[at] {
                b'\\' => at += 1,
                b'[' => at = end_of_class(pattern, at, false),
                b'(' => groups.push(false),
                b')' => {
                    let inner = groups.len() > 1 && groups.pop().unwrap_or_default();
                    shape.has_nested_repetition |= inner && repeats_without_end(pattern, at + 1);
                    repeats = inner;
                }
                b'|' if groups.len() == 1 => shape.has_open_choice = true,
                _ => repeats = repeats_without_end(pattern, at),
            }
            if let Some(last) = groups.last_mut() {
                *last |= repeats;
            }
            at += 1;
        }
        shape
    }
}

/// If `*`, `+` or `{2,}` is at this place.
fn repeats_without_end(pattern: &[u8], at: usize) -> bool {
    match pattern.get(at..) {
        Some([b'*' | b'+', ..]) => true,
        Some([b'{', rest @ ..]) => {
            let count = rest.split(|byte| *byte == b'}').next().unwrap_or_default();
            matches!(count, [least @ .., b','] if !least.is_empty() && least.iter().all(u8::is_ascii_digit))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes ends such a call with an exception, and the plugin adds nothing.
    #[test]
    fn patterns_that_are_wrong_together_are_left_out() {
        let mut prefixes = Prefixes::known();
        let patterns = [r"one_(?P<rest>[a-z]{4})", r"two_(?P<rest>[a-z]{4})"];
        assert_eq!(add(&mut prefixes, "plugin", &patterns), 0);
        assert!(Arc::ptr_eq(&prefixes, &Prefixes::known()));
        assert_eq!(add(&mut prefixes, "plugin", &patterns[..1]), 1);
        let text = prefixes.redact("one_abcd two_abcd".to_owned());
        assert!(text.is_ok_and(|text| text == "*** two_abcd"));
    }

    /// Hermes takes this one. No key needs so many groups inside each other.
    #[test]
    fn a_pattern_that_the_engine_refuses_is_left_out() {
        let mut prefixes = Prefixes::known();
        let pattern = ["one_", &"(?:".repeat(99), "a", &")".repeat(99)].concat();
        assert_eq!(add(&mut prefixes, "plugin", &[&pattern]), 0);
        assert!(Arc::ptr_eq(&prefixes, &Prefixes::known()));
    }
}
