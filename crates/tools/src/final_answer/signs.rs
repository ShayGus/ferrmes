//! What a text of the model says about itself: it announces work, it is only a fragment, it is a mark for "no reply", or
//! it repeats the summary of the chat.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::json_fmt::{compile_regex, is_space, strip};

/// The texts before a summary, one on each line, as Hermes writes them now or wrote them once.
const HANDOFFS: &str = include_str!("handoffs.txt");
const HANDOFF_MARKER: &str = "[CONTEXT COMPACTION — REFERENCE ONLY]";
const EARLIER_CONTEXT: &str = "[PRIOR CONTEXT — for reference only; not a new message]";
const EARLIER_CONTEXT_END: &str = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";

const SILENCE_MARKERS: [&str; 10] = [
    "[SILENT]", "SILENT", "NO_REPLY", "NO REPLY", "[静默]", "静默", "[沉默]", "沉默", "[审核]",
    "审核",
];

const MOST_CHARS_OF_FRAGMENT: usize = 24;
pub(super) const SENTENCE_ENDS: [char; 6] = ['.', '!', '?', '。', '！', '？'];
/// No answer begins with these before a letter. `$5`, `/tmp`, `(a)` and `:8080` are answers.
const NO_START: [char; 8] = ['?', '!', ',', ';', ':', ')', ']', '}'];

static ANNOUNCED_WORK: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"(?i)(?:\blet me now\b|\bi(?:['’])?ll now\b|\bi will now\b|\bnow i(?:['’]ll| will)\b",
        r"|\bnext[,:] i\b)[^.!?\n]{0,100}[.:…]?\s*$",
    ))
});

/// The last sentence is a plan in the first person. The Thai words say "I will give you", "I will", "next I will", and
/// "please let me" or "I will" with one of: start, try, check, fix, send, do, look, run, fire.
static PLAN_AT_END: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(concat!(
        r"(?i)(?:^|[.!?:。！？—–\n]\s*|…\s*)",
        r"(?:let(?:['’]s| me)\b|i(?:['’]ll| will| need to| should| am going to|['’]m going to)\b",
        r"|next[,:]? i\b|now i(?:['’]ll| will| need to)\b|first[,:]? i(?:['’]ll| will| need to)\b",
        r"|จะให้ผม|ผมจะ|ต่อไป(?:จะ|ผมจะ)",
        r"|ขอ(?:เริ่ม|ลอง|ตรวจ|แก้|ส่ง|ทำ|ดู)",
        r"|จะ(?:เริ่ม|ลอง|ตรวจ|แก้|ส่ง|ทำ|ดู|รัน|ยิง))",
        r"[^.!?\n。！？]{0,160}(?:[.:…]+)?\s*$",
    ))
});

static LETTER: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"\p{L}"));
static FOREIGN_LETTER: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"[\p{L}--[A-Za-z]]"));
static TASK_HEADING: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(r"(?m)^(?:## Historical Task Snapshot|## Active Task)[\s\x1c-\x1f]*\n")
});
static INVISIBLE: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"\p{Cf}"));
static EDGE_PUNCTUATION: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"^[\p{P}--\[\]]+|[\p{P}--\[\]]+$"));

/// A short text that ends with the next work, such as "Let me now check the log." (`trailing_continue_intent`).
pub(super) fn ends_with_announced_work(text: &str) -> bool {
    let text = strip(text);
    text.chars().count() <= 400 && ANNOUNCED_WORK.is_match(text)
}

/// Thoughts that end with a plan (`promoted_reasoning_announces_action`). Their length says nothing.
pub(super) fn ends_with_plan(thoughts: &str) -> bool {
    PLAN_AT_END.is_match(last_chars(strip(thoughts), 240))
}

fn last_chars(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().take(count).last();
    start.map_or(text, |(start, _)| &text[start..])
}

/// A piece of a broken answer: a word in another script than the one of the chat, or a start in the middle of a sentence
/// (`looks_like_degenerate_final`). A short answer such as `42` or `Done.` is none.
pub(super) fn is_fragment(text: &str, question: &Value) -> bool {
    let text = strip(text);
    if text.chars().count() > MOST_CHARS_OF_FRAGMENT || text.ends_with(SENTENCE_ENDS) {
        return false;
    }
    if let Some(rest) = text.strip_prefix(NO_START)
        && LETTER.find(rest).is_some_and(|letter| letter.start() == 0)
    {
        return true;
    }
    LETTER.is_match(text)
        && !text.contains(|ch: char| ch.is_ascii_alphanumeric())
        && !has_foreign_letter(question)
}

fn has_foreign_letter(content: &Value) -> bool {
    match content {
        Value::String(text) => FOREIGN_LETTER.is_match(text),
        Value::Array(parts) => parts.iter().any(|part| {
            let kind = part["type"].as_str().unwrap_or_default().to_lowercase();
            let is_text = ["text", "input_text", "output_text"].contains(&strip(&kind));
            let text = if is_text { &part["text"] } else { part };
            text.as_str()
                .is_some_and(|text| FOREIGN_LETTER.is_match(text))
        }),
        _ => false,
    }
}

/// The whole text is a mark for "no reply" (`is_intentional_silence_response`).
pub(super) fn is_silence_marker(text: &str) -> bool {
    let text = strip(text);
    text.chars().count() <= 64
        && [text, &EDGE_PUNCTUATION.replace_all(text, "")]
            .iter()
            .any(|form| SILENCE_MARKERS.contains(&canonical(form).as_str()))
}

fn canonical(marker: &str) -> String {
    let visible = INVISIBLE.replace_all(marker, "").to_uppercase();
    let words: Vec<_> = visible
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ").replace("[ ", "[").replace(" ]", "]")
}

/// The text is the summary that stands in the chat in place of earlier messages, and no answer (`_handoff_echo_action`).
pub(super) fn repeats_summary(text: &str) -> bool {
    text.starts_with(EARLIER_CONTEXT)
        || !text.contains(EARLIER_CONTEXT_END)
            && (HANDOFFS.lines().any(|handoff| text.starts_with(handoff))
                || paraphrases_summary(text))
}

/// The marker alone is not enough: an answer can speak about it.
fn paraphrases_summary(text: &str) -> bool {
    let Some(rest) = text.strip_prefix(HANDOFF_MARKER) else {
        return false;
    };
    let start = rest.chars().take(400).collect::<String>().to_lowercase();
    (start.contains("compacted") || start.contains("handoff")) && TASK_HEADING.is_match(text)
}
