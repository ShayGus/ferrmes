//! Takes the thoughts out of the text of a model. Some models write them between marks, such as `<think>` and
//! `</think>`, and some write there how they want to use a tool.
//!
//! The marks and the rules are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{mem, sync::LazyLock};

use ferrmes_redact::python::is_space;
use regex::Regex;

use super::text::pattern;

const MARKS: [&str; 10] = [
    "think",
    "thinking",
    "reasoning",
    "thought",
    "REASONING_SCRATCHPAD",
    "思考",
    "反思",
    "推理",
    "推敲",
    "mm:think",
];
const TOOL_MARKS: [&str; 6] = [
    "tool_call",
    "tool_calls",
    "tool_result",
    "function_call",
    "function_calls",
    "toolcall",
];

/// Takes the thoughts out of an answer that comes in parts. A mark can be split over two parts.
///
/// Hermes `StreamingThinkScrubber` in `agent/think_scrubber.py`.
pub(super) struct Filter {
    is_in_thoughts: bool,
    /// The end of the text so far, if it can be the start of a mark.
    held: String,
    /// Whether the visible text is empty or ends with a line break. A mark in a sentence begins no thoughts.
    is_new_line: bool,
    /// The thoughts of the last part.
    hidden: String,
}

/// A mark in a text.
struct Mark<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    is_closing: bool,
}

impl Mark<'_> {
    /// The mark that ends these thoughts.
    fn end_in<'a>(&self, later: &'a [Mark<'a>]) -> Option<&'a Mark<'a>> {
        let name = self.name.to_lowercase();
        let mut ends = later.iter().filter(|mark| mark.is_closing);
        let end = ends.find(|mark| mark.name.to_lowercase() == name);
        end.filter(|_| !self.is_closing)
    }
}

impl Filter {
    pub(super) fn new() -> Self {
        Self {
            is_in_thoughts: false,
            held: String::new(),
            is_new_line: true,
            hidden: String::new(),
        }
    }

    /// The thoughts that the last part had between the marks.
    pub(super) fn take_hidden(&mut self) -> String {
        mem::take(&mut self.hidden)
    }

    /// Returns what a person may see of the next part.
    pub(super) fn add(&mut self, part: &str) -> String {
        let text = mem::take(&mut self.held) + part;
        let mut rest = text.as_str();
        let mut visible = String::new();
        self.hidden.clear();
        loop {
            let marks = marks_in_small_letters(rest);
            if self.is_in_thoughts {
                let Some(end) = marks.iter().find(|mark| mark.is_closing) else {
                    break;
                };
                self.hidden += &rest[..end.start];
                rest = &rest[end.end..];
                self.is_in_thoughts = false;
                continue;
            }
            // A pair of marks has thoughts everywhere, an open mark only at the start of a line.
            let next = marks.iter().enumerate().find_map(|(place, mark)| {
                if let Some(end) = mark.end_in(&marks[place..]) {
                    let thoughts = rest.get(mark.end..end.start).unwrap_or_default();
                    return Some((mark.start, end.end, Some(thoughts)));
                }
                let is_open = !mark.is_closing && self.is_start_of_line(&rest[..mark.start]);
                is_open.then_some((mark.start, mark.end, None))
            });
            let Some((start, end, thoughts)) = next else {
                break;
            };
            let is_open = thoughts.is_none();
            self.hidden += thoughts.unwrap_or_default();
            self.show(&rest[..start], &mut visible);
            self.is_in_thoughts = is_open;
            rest = &rest[end..];
        }
        let held = start_of_mark(rest);
        if self.is_in_thoughts {
            self.hidden += &rest[..held];
        } else {
            self.show(&rest[..held], &mut visible);
        }
        rest[held..].clone_into(&mut self.held);
        visible
    }

    /// The answer is over. Returns the end of its text that was no mark.
    pub(super) fn end(&mut self) -> String {
        let last = mem::replace(self, Self::new());
        if last.is_in_thoughts {
            String::new()
        } else {
            last.held
        }
    }

    fn is_start_of_line(&self, before: &str) -> bool {
        match before.rsplit_once('\n') {
            Some((_, line)) => line.trim().is_empty(),
            None => self.is_new_line && before.trim().is_empty(),
        }
    }

    fn show(&mut self, text: &str, visible: &mut String) {
        static CLOSING_MARK: LazyLock<Regex> =
            LazyLock::new(|| pattern(&format!("</(?:{})>[ \\t\\n\\r]*", MARKS.join("|"))));
        let text = CLOSING_MARK.replace_all(text, "");
        if !text.is_empty() {
            self.is_new_line = text.ends_with('\n');
            *visible += &text;
        }
    }
}

fn marks_in(text: &str) -> Vec<Mark<'_>> {
    static MARK: LazyLock<Regex> =
        LazyLock::new(|| pattern(&format!("<(/?)({})>", MARKS.join("|"))));
    let found = MARK.captures_iter(text);
    let found = found.filter_map(|mark| {
        let (all, slash, name) = (mark.get(0)?, mark.get(1)?, mark.get(2)?);
        Some(Mark {
            start: all.start(),
            end: all.end(),
            name: name.as_str(),
            is_closing: !slash.is_empty(),
        })
    });
    found.collect()
}

/// Hermes looks for the marks in small letters, and uses their places in the text itself. The Turkish `İ` has two small
/// letters, so each one before a mark moves the place by one letter.
fn marks_in_small_letters(text: &str) -> Vec<Mark<'_>> {
    let (mut seen, mut count) = (0, 0);
    // The places come in their order.
    let mut moved = |place: usize| {
        count += text[seen..place].matches('İ').count();
        seen = place;
        let more = text[place..].char_indices().nth(count);
        more.map_or(text.len(), |(more, _)| place + more)
    };
    let mut marks = marks_in(text);
    for mark in &mut marks {
        (mark.start, mark.end) = (moved(mark.start), moved(mark.end));
    }
    marks
}

/// The place of the last letters that can be the start of a mark, or the end of the text.
fn start_of_mark(text: &str) -> usize {
    let is_start = |text: &str| {
        let name = text.strip_prefix('/').unwrap_or(text);
        MARKS.iter().any(|mark| {
            let start = mark.get(..name.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(name))
        })
    };
    let start = text.rfind('<');
    let start = start.filter(|start| is_start(&text[start + 1..]));
    start.unwrap_or(text.len())
}

/// Takes the thoughts and the tools out of a whole text.
///
/// Hermes `strip_think_blocks` in `agent/agent_runtime_helpers.py`.
pub(super) fn without_thoughts(text: &str) -> String {
    /// Some models write the name of a group before the name of a tool mark.
    const GROUP: &str = r"(?:[\w.-]+:)?";
    /// Each pattern works on what the ones before it left. `$1` stands for what stays.
    static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let (marks, tools) = (MARKS.join("|"), TOOL_MARKS.join("|"));
        let thoughts = MARKS.map(|mark| format!("(?s)<{mark}>.*?</{mark}>"));
        let calls =
            TOOL_MARKS.map(|mark| format!(r"(?s)<{GROUP}{mark}\b[^>]*>.*?</{GROUP}{mark}>"));
        let others = [
            r"(?s)(^|[\n\r.!?:])[ \t]*<function\b[^>]*\bname\s*=[^>]*>.*?</function>".to_owned(),
            // Thoughts that do not end.
            format!(r"(?s)(?:^|\n)[ \t]*<(?:{marks})\b[^>]*>.*"),
            format!(r"</?(?:{marks})>\s*"),
            format!(r"</(?:{GROUP}(?:{tools}|function))>\s*"),
            // A tool call that does not end, or a line with a rest of one.
            format!(
                r"(?s)(?:^|\n)[ \t]*<{GROUP}(?:{tools})\b[^>]*>.*|(?:^|\n)[ \t]*[\w.:-]*</?arg_(?:key|value)\b[^\n]*|(?:^|\n)[^\n<]*</arg_(?:key|value)>[ \t\r]*(?m:$)"
            ),
        ];
        let all = thoughts.into_iter().chain(calls).chain(others);
        all.map(|words| pattern(&words)).collect()
    });
    if !text.contains('<') {
        return text.to_owned();
    }
    PATTERNS.iter().fold(text.to_owned(), |text, pattern| {
        pattern.replace_all(&text, "$1").into_owned()
    })
}

/// The texts between two marks. As in Hermes, those of one mark stand before those of the next.
///
/// `_INLINE_REASONING_PATTERNS` in `agent/agent_runtime_helpers.py`.
pub(super) fn between_marks(text: &str) -> Vec<String> {
    static PAIRS: LazyLock<[Regex; 10]> =
        LazyLock::new(|| MARKS.map(|mark| pattern(&format!("(?s)<{mark}>(.*?)</{mark}>"))));
    if !text.contains('<') {
        return Vec::new();
    }
    PAIRS.iter().flat_map(|pair| texts_of(pair, text)).collect()
}

/// The same for the first mark alone. Hermes looks for no other in a text that came in blocks.
pub(super) fn between_first_marks(text: &str) -> Option<String> {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| pattern("(?s-i)<think>(.*?)</think>"));
    let texts = texts_of(&PAIR, text).filter(|text| !text.is_empty());
    let texts: Vec<_> = texts.collect();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}

/// The same where the mark at the end has another name than the one at the start.
pub(super) fn between_any_marks(text: &str) -> Option<String> {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| {
        let marks = MARKS.join("|");
        pattern(&format!("(?s)<(?:{marks})>(.*?)</(?:{marks})>"))
    });
    let texts = texts_of(&PAIR, text).filter(|text| !text.is_empty());
    let texts: Vec<_> = texts.collect();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}

fn texts_of(pair: &Regex, text: &str) -> impl Iterator<Item = String> {
    let texts = pair.captures_iter(text);
    texts.map(|text| text[1].trim_matches(is_space).to_owned())
}

/// Whether an answer without a visible word has thoughts. As in Hermes, only three marks count.
pub(super) fn has_mark(text: &str) -> bool {
    static MARK: LazyLock<Regex> = LazyLock::new(|| pattern("<(?:think|thinking|reasoning)>"));
    MARK.is_match(text)
}

/// Whether an answer that was cut has thoughts. As in Hermes, only four marks count, also with a word more.
pub(super) fn has_open_mark(text: &str) -> bool {
    static MARK: LazyLock<Regex> =
        LazyLock::new(|| pattern("<(?:think|thinking|reasoning|REASONING_SCRATCHPAD)[^>]*>"));
    MARK.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(filter: &mut Filter, parts: &[&str]) -> String {
        let visible: String = parts.iter().map(|part| filter.add(part)).collect();
        visible + &filter.end()
    }

    /// The cases of `tests/agent/test_think_scrubber.py` in Hermes. More cases are in `answers.json`.
    #[test]
    fn a_mark_can_come_in_parts() {
        for (parts, visible) in [
            (&["<", "think>reasoning</think>done"][..], "done"),
            (&["word<", "think>prose</think>more"], "wordmore"),
            (
                &["<think>", "Let me check their config", "</think>", "done"],
                "done",
            ),
            (&["<think>", "The user wants", " to know something"], ""),
            (
                &["<思", "考>让我想想", "……</思考>", "\n答案是 42"],
                "\n答案是 42",
            ),
            (
                &["<mm:th", "ink>secret plan", "</mm:think>", "Answer."],
                "Answer.",
            ),
            // Hermes loses a letter here.
            (&["<think>İstanbul</think>Yes."], "es."),
            (
                &["Hello ", "world ", "how ", "are ", "you?"],
                "Hello world how are you?",
            ),
        ] {
            assert_eq!(all(&mut Filter::new(), parts), visible, "{parts:?}");
        }
        let text = "<think>x</think>Hello world";
        let letters: Vec<_> = text
            .char_indices()
            .map(|(place, _)| &text[place..=place])
            .collect();
        assert_eq!(all(&mut Filter::new(), &letters), "Hello world");
    }

    /// `test_flush_restores_stream_start_boundary` and `test_flush_partial_tag_tail_does_not_poison_next_stream`.
    #[test]
    fn the_next_answer_begins_new() {
        for (before, end) in [("word", ""), ("word<", "<"), ("<think>hanging", "")] {
            let mut filter = Filter::new();
            filter.add(before);
            assert_eq!(filter.end(), end);
            assert_eq!(
                all(&mut filter, &["<think>hidden", "</think>Hello"]),
                "Hello"
            );
        }
    }

    /// `test_final_response_strip_hides_chinese_tags` and
    /// `test_final_response_strip_hides_block_orphan_and_unterminated`.
    #[test]
    fn a_whole_text_has_no_thoughts() {
        let text = "<反思>内部推理</反思>最终答案\n<推理>未闭合的推理";
        assert_eq!(without_thoughts(text), "最终答案");
        let text = "a <mm:think>hidden</mm:think> b. Report.</mm:think>Fixed.\n<mm:think>open";
        assert_eq!(without_thoughts(text), "a  b. Report.Fixed.");
        // `test_mixed_case_closed_pair_stripped` and
        // `test_mismatched_generic_tool_tags_preserve_opener_and_payload`.
        for (text, visible) in [
            ("<THINK>upper</THINK>final", "final"),
            ("<Thinking>mixed</Thinking>final", "final"),
            (
                "before <tool_call>{x}</function_call> after",
                "before <tool_call>{x}after",
            ),
            (
                "before <function_calls>{x}</tool_calls> after",
                "before <function_calls>{x}after",
            ),
        ] {
            assert_eq!(without_thoughts(text), visible);
        }
    }
}
