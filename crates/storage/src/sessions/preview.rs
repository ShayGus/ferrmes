//! The short text that stands for a chat in a list: the start of its first question.
//!
//! A program can put the text of a skill into that question. Then the list shows what the person typed. The rules and the
//! texts are those of `_state/common.py` and `session_rules/turns.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use crate::hermes_format::is_whitespace;

/// A statement with `/*preview*/` in place of it reads the text for [`preview`].
pub(super) const SQL: &str = include_str!("preview.sql");

const LONGEST: usize = 60;
/// Stands between the start and the end of a long text (`SKILL_EXCERPT_JOINT` in Hermes).
const JOINT: char = '\u{1e}';

pub(super) fn preview(start: &str) -> String {
    let text = strip(start).replace(['\n', '\r'], " ");
    let text = as_typed(&text).unwrap_or_else(|| before_joint(&text).to_owned());
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text,
    }
}

/// What a person typed for a question with a skill. `None`: the question has none, or a name of it is missing.
///
/// The text has no line breaks any more, so the marks of Hermes that start with one are not in it.
fn as_typed(text: &str) -> Option<String> {
    const LOADED: &str = "[IMPORTANT: The \"";
    const INVOKED: &str = "[IMPORTANT: The user has invoked the ";
    if let Some(rest) = text.strip_prefix(LOADED) {
        let typed = words(after_loaded_skills(text));
        if !typed.is_empty() {
            return Some(typed);
        }
        let (name, _) = rest.split_once('"')?;
        return (!name.is_empty()).then(|| format!("/{name}"));
    }
    let rest = text.strip_prefix(INVOKED)?;
    let name = rest.strip_prefix('"').and_then(|rest| rest.split_once('"'));
    let name = name.map_or("", |(name, _)| strip(name));
    let instruction = instruction(text).map(|text| words(before_joint(text)));
    let instruction = instruction.filter(|text| !text.is_empty());
    if name.is_empty() {
        return instruction;
    }
    let slash = if name.starts_with('/') { "" } else { "/" };
    Some(match instruction {
        Some(instruction) => format!("{slash}{name} — {instruction}"),
        None => format!("{slash}{name}"),
    })
}

/// The text after the last skill that a chat app put before the question.
fn after_loaded_skills(text: &str) -> &str {
    const END: &str = "then run them with the terminal tool using the absolute path.";
    const FILES: &str = "[This skill has supporting files";
    const FILES_END: &str = "/scripts/foo.js`).";
    // Their ends start or end with a line break.
    const WITHOUT_END: [&str; 2] = ["[Skill config (", "[Skill setup note: "];
    let mut rest = text.rsplit_once(END).map_or("", |(_, rest)| strip(rest));
    while let Some(files) = rest.strip_prefix(FILES) {
        rest = files
            .split_once(FILES_END)
            .map_or("", |(_, rest)| strip(rest));
    }
    if WITHOUT_END.iter().any(|start| rest.starts_with(start)) {
        return "";
    }
    rest
}

/// What the person wrote after the name of the skill. The text of the skill can have the same words, so the last ones
/// count. With more than one skill, the words of the person stand after a line break.
fn instruction(text: &str) -> Option<&str> {
    const MANY: &str = " skill bundle,";
    const ONE: &str = "The full skill content is loaded below.]";
    const START: &str =
        "The user has provided the following instruction alongside the skill invocation: ";
    if text.contains(MANY) || !text.contains(ONE) {
        return None;
    }
    text.rsplit_once(START).map(|(_, rest)| strip(rest))
}

fn before_joint(text: &str) -> &str {
    text.split(JOINT).next().unwrap_or_default()
}

fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

fn words(text: &str) -> String {
    let words = text.split(is_whitespace).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}
