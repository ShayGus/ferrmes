//! The parts of a command line between `;`, `&&`, `||`, `|` and `&`, and the exit code of one of them.

use crate::text::{Quotes, python_strip, split_words};

/// What stands behind a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    /// `;` or a new line.
    Next,
    And,
    Or,
    Pipe,
    Background,
}

#[derive(Debug)]
pub(crate) struct Segment {
    pub(crate) words: Vec<String>,
    operator: Option<Operator>,
}

/// The operator at the start of the text, and its length. `before` is the sign in front of it.
fn operator_at(text: &str, before: Option<u8>) -> Option<(Operator, usize)> {
    let operator = match text.as_bytes() {
        [b'&', b'&', ..] => (Operator::And, 2),
        [b'|', b'|', ..] => (Operator::Or, 2),
        [b'|', b'&', ..] => (Operator::Pipe, 2),
        [b'\n' | b';', ..] => (Operator::Next, 1),
        [b'|', ..] => (Operator::Pipe, 1),
        // `&>file`, `>&2` and `<&3` move the output or the input.
        [b'&', b'>', ..] => return None,
        [b'&', ..] if !matches!(before, Some(b'<' | b'>')) => (Operator::Background, 1),
        _ => return None,
    };
    Some(operator)
}

/// The parts of the command. A line that is not complete has none.
pub(crate) fn split(command: &str, quotes: Quotes) -> Vec<Segment> {
    parts(command)
        .and_then(|parts| {
            let segments = parts.into_iter().map(|(text, operator)| {
                let words = split_words(text, quotes).ok()?;
                (!words.is_empty()).then_some(Segment { words, operator })
            });
            segments.collect()
        })
        .unwrap_or_default()
}

fn parts(command: &str) -> Option<Vec<(&str, Option<Operator>)>> {
    let bytes = command.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut is_escaped = false;
    let mut at = 0;
    // Every sign that counts here is ASCII, and no byte of another letter looks like one.
    while let Some(&byte) = bytes.get(at) {
        if is_escaped || (byte == b'\\' && quote != Some(b'\'')) {
            is_escaped = !is_escaped;
        } else if quote.is_some() || matches!(byte, b'\'' | b'"') {
            quote = match quote {
                Some(open) if open == byte => None,
                open => open.or(Some(byte)),
            };
        } else if byte.is_ascii()
            && let Some((operator, length)) = operator_at(
                &command[at..],
                at.checked_sub(1).map(|before| bytes[before]),
            )
        {
            let text = python_strip(&command[start..at]);
            if text.is_empty() {
                return None;
            }
            parts.push((text, Some(operator)));
            at += length;
            start = at;
            continue;
        }
        at += 1;
    }
    if quote.is_some() || is_escaped {
        return None;
    }
    let rest = python_strip(&command[start..]);
    if !rest.is_empty() {
        parts.push((rest, None));
    } else if let Some((_, last)) = parts.last()
        && *last != Some(Operator::Next)
    {
        return None;
    }
    Some(parts)
}

/// The exit code of the part with this number, when the shell shows it. `code` is the one of the whole line.
///
/// A later part behind `;`, a `||` and the background hide it, and `&&` shows only a success. In a pipeline the shell gives
/// the code of the last part, so the one of the first comes from `pipeline`. A pipeline behind `&&` may not have run, and
/// `pipeline` is the one of an earlier one then.
pub(crate) fn code_of(
    segments: &[Segment],
    number: usize,
    code: i32,
    pipeline: Option<&[i64]>,
) -> Option<i64> {
    let operators: Vec<_> = segments.iter().map(|segment| segment.operator).collect();
    let (_, between) = operators.split_last()?;
    if operators.contains(&Some(Operator::Background)) {
        return None;
    }
    let after = |operator: fn(Operator) -> bool, from: usize| {
        let found = between[from..]
            .iter()
            .rposition(|found| found.is_some_and(operator));
        found.map_or(from, |at| from + at + 1)
    };
    let first = after(|operator| operator == Operator::Next, 0);
    if number < first {
        return None;
    }
    let has = |operator| between[first..].contains(&Some(operator));
    if has(Operator::Or) {
        return None;
    }
    if has(Operator::Pipe) {
        let starts_pipeline = number == after(|operator| operator != Operator::Pipe, first);
        let has_run = !has(Operator::And) || code == 0;
        return match pipeline {
            Some([own, _, ..]) if has_run && starts_pipeline => Some(*own),
            _ => None,
        };
    }
    (code == 0 || !has(Operator::And)).then_some(i64::from(code))
}
