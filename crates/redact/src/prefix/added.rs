//! Patterns that a plugin adds.

use std::sync::{Arc, PoisonError, RwLock};

use super::{Prefixes, end_of_class, known::KNOWN, start_of};
use crate::{
    pattern::{Flags, Pattern, PatternError},
    python::{is_digit, is_space, repr},
};

/// The name of the logger in Hermes.
const LOG: &str = "agent.redact";

/// Why a plugin cannot add its patterns. The text is the one of the exception in Hermes.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct AddError(#[from] PatternError);

/// The patterns of each plugin. The plugins are in the order of their first patterns, and a search tries the patterns
/// in this order.
#[derive(Debug, Default)]
pub(crate) struct Added(Vec<(String, Vec<String>)>);

impl Added {
    fn all(&self) -> impl Iterator<Item = &str> {
        let patterns = self.0.iter().flat_map(|(_, patterns)| patterns);
        patterns.map(String::as_str)
    }

    /// Adds the patterns of a plugin that can be used, puts a new search with them into `prefixes`, and gives their
    /// number. The texts of the log are from Hermes.
    ///
    /// After an error, the search is the old one. But the patterns stay here, so the next plugin gets an error too.
    pub(crate) fn add(
        &mut self,
        prefixes: &RwLock<Arc<Prefixes>>,
        source: &str,
        patterns: &[&str],
    ) -> Result<usize, AddError> {
        let accepted = self.accepted(source, patterns)?;
        if accepted.is_empty() {
            return Ok(0);
        }
        let count = accepted.len();
        match self.0.iter_mut().find(|(known, _)| known == source) {
            Some((_, patterns)) => patterns.extend(accepted),
            None => self.0.push((source.to_owned(), accepted)),
        }
        // Two good patterns can be wrong together, for example with the same name for a group.
        let all: Vec<&str> = KNOWN.into_iter().chain(self.all()).collect();
        let new = Prefixes::new(&all)?;
        new.check()?;
        *prefixes.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
        tracing::info!(target: LOG, "{source}: registered {count} redaction pattern(s)");
        Ok(count)
    }

    /// The patterns that can be used and are new.
    fn accepted(&self, source: &str, patterns: &[&str]) -> Result<Vec<String>, AddError> {
        let mut accepted: Vec<String> = Vec::new();
        for pattern in patterns {
            let pattern = pattern.trim_matches(is_space);
            if pattern.is_empty() {
                tracing::warn!(target: LOG, "{source}: skipping empty/non-string redaction pattern");
                continue;
            }
            match check(pattern) {
                Ok(()) => {}
                Err(error @ PatternError::Other(_)) => return Err(error.into()),
                Err(error) => {
                    let pattern = repr(pattern);
                    tracing::warn!(
                        target: LOG,
                        "{source}: skipping invalid redaction pattern {pattern} ({error})"
                    );
                    continue;
                }
            }
            if let Some(reason) = refusal(pattern) {
                let pattern = repr(pattern);
                tracing::warn!(target: LOG, "{source}: skipping redaction pattern {pattern} — {reason}");
                continue;
            }
            let new = accepted.iter().map(String::as_str);
            let known: Vec<&str> = KNOWN.into_iter().chain(self.all()).chain(new).collect();
            if known.contains(&pattern) {
                let pattern = repr(pattern);
                tracing::debug!(target: LOG, "{source}: redaction pattern {pattern} already registered");
                continue;
            }
            accepted.push(pattern.to_owned());
        }
        Ok(accepted)
    }
}

/// If the pattern is right for Python, and `fancy-regex` can use it.
fn check(pattern: &str) -> Result<(), PatternError> {
    Pattern::new(pattern, Flags::NONE)?;
    // The search has more groups around the pattern, and `fancy-regex` has a limit for groups inside each other.
    match Prefixes::new(&[pattern]).and_then(|alone| alone.check()) {
        Err(error @ PatternError::Engine(_)) => Err(error),
        _ => Ok(()),
    }
}

/// Why a pattern would make the search wrong or slow.
fn refusal(pattern: &str) -> Option<&'static str> {
    let shape = Shape::of(pattern);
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
    fn of(pattern: &str) -> Self {
        let signs = pattern.as_bytes();
        let mut shape = Self::default();
        // For each open group, if it has a repetition without an end.
        let mut groups = vec![false];
        let mut at = 0;
        while at < signs.len() {
            let mut repeats = false;
            match signs[at] {
                b'\\' => at += 1,
                b'[' => at = end_of_class(signs, at, false),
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
fn repeats_without_end(pattern: &str, at: usize) -> bool {
    // A part of a letter is no such sign.
    let Some(rest) = pattern.get(at..) else {
        return false;
    };
    let least = rest
        .strip_prefix('{')
        .and_then(|rest| rest.split_once('}'))
        .and_then(|(count, _)| count.strip_suffix(','));
    rest.starts_with(['*', '+'])
        || least.is_some_and(|least| !least.is_empty() && least.chars().all(is_digit))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes takes both. No key needs so many groups inside each other.
    #[test]
    fn a_pattern_with_too_many_groups_is_left_out() {
        let prefixes = RwLock::new(Prefixes::known());
        let mut added = Added::default();
        for (groups, count) in [(60, 1), (61, 0)] {
            let pattern = ["one_", &"(?:".repeat(groups), "a", &")".repeat(groups)].concat();
            let new = added.add(&prefixes, "one", &[&pattern]);
            assert!(new.is_ok_and(|new| new == count), "{groups}");
        }
        let new = added.add(&prefixes, "two", &["two_[a-z]{4}"]);
        assert!(new.is_ok_and(|new| new == 1));
    }
}
