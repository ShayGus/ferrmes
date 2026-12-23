//! Keeps the thoughts of a model out of the chat. It is all of `gateway/stream_consumer_think.py` of Hermes.
//!
//! Some models write `<think>...</think>` into their text. The agent removes it at the end, but live text goes out
//! before that.

use serde_json::{Value, json};

use super::{LiveText, NEEDS, Result, method};
use crate::gateway::{
    delivery::{pattern::Pattern, python_text::is_blank},
    rules::Rule,
};

/// The names of the tags, as in `agent/think_scrubber.py`.
macro_rules! tags {
    ($before:literal, $between:literal, $after:literal) => {
        concat!(
            $before,
            "think",
            $between,
            "thinking",
            $between,
            "reasoning",
            $between,
            "thought",
            $between,
            "reasoning_scratchpad",
            $between,
            "思考",
            $between,
            "反思",
            $between,
            "推理",
            $between,
            "推敲",
            $between,
            "mm:think",
            $after
        )
    };
}
static START: Pattern = Pattern::new(tags!("<(?:", "|", ")>"), "i");
static END: Pattern = Pattern::new(tags!("</(?:", "|", ")>"), "i");
static END_WITH_SPACE: Pattern = Pattern::new(tags!("</(?:", "|", r")>[ \t\n\r]*"), "i");
const STARTS: &str = tags!("<", "> <", ">");
/// The longest tag for an end, in code points.
const LONGEST_END: usize = "</reasoning_scratchpad>".len();

pub(super) const RULES: &[Rule] = &[
    method!(
        "gateway.stream_consumer_think:StreamThinkFilterMixin._filter_and_accumulate",
        |live, text: String| live.add_without_thoughts(&text)
    ),
    method!(
        "gateway.stream_consumer_think:StreamThinkFilterMixin._flush_think_buffer",
        |live| live.end_thoughts()
    ),
    Rule::plain(
        "gateway.stream_consumer_think:StreamThinkFilterMixin._strip_orphan_close_tags",
        &[],
        |call| Some(without_ends(&call.get::<String>("text")?).into()),
    ),
];

/// Removes each end without a start.
fn without_ends(text: &str) -> String {
    END_WITH_SPACE.remove(text)
}

/// The end of the text that can still become a tag for a start. No tag has a second `<`.
fn open_start(text: &str) -> &str {
    let end = &text[text.rfind('<').unwrap_or(text.len())..];
    let start = end.to_ascii_lowercase();
    let mut tags = STARTS.split(' ');
    let is_open = tags.any(|tag| tag.len() > start.len() && tag.starts_with(&start));
    if is_open { end } else { "" }
}

impl LiveText<'_> {
    /// Whether a tag here begins a thought: only spaces are before it in the line. A text that only talks about the
    /// tag is no thought.
    /// It is `gateway.stream_consumer_think:StreamThinkFilterMixin._at_block_boundary` of Hermes.
    fn begins_line(&self, text: &str, at: usize) -> bool {
        let shown = &self.state.accumulated;
        match text[..at].rfind('\n') {
            Some(line) => is_blank(&text[line + 1..at]),
            None => (shown.is_empty() || shown.ends_with('\n')) && is_blank(&text[..at]),
        }
    }

    pub(super) fn add_without_thoughts(&mut self, text: &str) {
        let all = std::mem::take(&mut self.state.think_buffer) + text;
        let mut rest = all.as_str();
        while !rest.is_empty() {
            if self.state.in_think_block {
                let Some(tag) = END.find(rest) else {
                    // The end of this text can be the start of the tag.
                    let last = rest.char_indices().rev().nth(LONGEST_END - 1);
                    rest[last.map_or(0, |(at, _)| at)..].clone_into(&mut self.state.think_buffer);
                    return;
                };
                self.state.in_think_block = false;
                rest = &rest[tag.end..];
                continue;
            }
            let mut tags = START
                .all(rest)
                .filter_map(|found| found.get(0).map(|tag| tag.range()));
            if let Some(tag) = tags.find(|tag| self.begins_line(rest, tag.start)) {
                self.append(&rest[..tag.start]);
                self.state.in_think_block = true;
                rest = &rest[tag.end..];
                continue;
            }
            let open = open_start(rest);
            if open.is_empty() {
                self.append(&without_ends(rest));
            } else {
                self.append(&rest[..rest.len() - open.len()]);
                open.clone_into(&mut self.state.think_buffer);
            }
            return;
        }
    }

    /// The text ends here, so the rest is no tag.
    pub(super) fn end_thoughts(&mut self) {
        if !self.state.think_buffer.is_empty() && !self.state.in_think_block {
            let text = std::mem::take(&mut self.state.think_buffer);
            self.append(&without_ends(&text));
        }
    }
}
