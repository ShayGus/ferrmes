//! The signs of a block of code: three `` ` `` before it and after it.
//! It is all of `gateway/stream_consumer_fences.py` of Hermes.

use std::ops::Range;

use serde_json::Value;

use super::{
    pattern::Pattern,
    python_text::{after_letters, len},
    values::any,
};
use crate::gateway::rules::{
    Answer, Rule,
    values::{Object, Tuple},
};

pub(super) const FENCE: &str = "```";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.stream_consumer_fences:escape_code_fences_for_display",
        &[],
        |call| {
            Some(match any(call, "text")? {
                Value::String(text) => text.replace(FENCE, r"\`\`\`").into(),
                _ => Answer::of(&Object::argument("text"))?,
            })
        },
    ),
    Rule::plain(
        "gateway.stream_consumer_fences:open_code_fence_span",
        &[],
        |call| {
            let (text, upto): (String, usize) = (call.get("text")?, call.get("upto")?);
            let line = open_block(&text, after_letters(&text, upto));
            Answer::of(&line.map(|line| Tuple {
                items: [line.start, line.end].map(|place| len(&text[..place])),
            }))
        },
    ),
    Rule::plain(
        "gateway.stream_consumer_fences:ensure_closed_code_fences",
        &[],
        |call| {
            Some(match any(call, "text")? {
                Value::String(text) => with_closed_blocks(&text).into(),
                _ => Answer::of(&Object::argument("text"))?,
            })
        },
    ),
];

/// The first line of the block of code that is still open at `end`. The line can go on after `end`.
pub(super) fn open_block(text: &str, end: usize) -> Option<Range<usize>> {
    let head = &text[..end];
    if head.matches(FENCE).count().is_multiple_of(2) {
        return None;
    }
    let start = head.rfind(FENCE)?;
    let line_end = text[start..]
        .find('\n')
        .map_or(text.len(), |length| start + length);
    Some(start..line_end)
}

/// Closes a block of code and a `` ` `` that have no end. Without that, all text after them is shown as code.
pub(super) fn with_closed_blocks(text: &str) -> String {
    static BLOCK: Pattern = Pattern::new(r"```.*?```", "s");
    static REST: Pattern = Pattern::new(r"```[^`]*$", "");
    let mut result = text.to_owned();
    if text.matches(FENCE).count() % 2 == 1 {
        result.truncate(text.trim_end_matches('\n').len());
        result += "\n```";
    }
    if REST.remove(&BLOCK.remove(&result)).matches('`').count() % 2 == 1 {
        result.push('`');
    }
    result
}
