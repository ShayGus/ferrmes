//! The text that Hermes puts around a skill in a message, and what the person typed.

use std::sync::LazyLock;

use regex::Regex;

use super::texts::{
    AUTO_LOAD_PREFIX, BUNDLE_FIRST_SKILL_BLOCK, BUNDLE_MARKER, BUNDLE_USER_INSTRUCTION,
    RUNTIME_NOTE, SINGLE_SKILL_INSTRUCTION, SINGLE_SKILL_MARKER, SKILL_DIR_NOTE_END,
    SKILL_INVOCATION_PREFIX, SUPPORTING_FILES_END,
};
use crate::python::{is_space, pattern, strip, words};

/// Between the start and the end of a long text in a preview.
const JOINT: char = '\u{1e}';

fn one_line(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

/// The text between a mark and the next one.
fn between(rest: &str, stop: &str) -> Option<String> {
    let text = strip(rest.split(stop).next().unwrap_or_default());
    (!text.is_empty()).then(|| text.to_owned())
}

/// What a person typed. `known` has the texts that this gateway put before a message. A text without a skill is
/// `Ok(None)`.
pub(super) fn instruction(content: &str, known: &[String]) -> Result<Option<String>, IsPlain> {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"^\[IMPORTANT: The "([^"]*)" skill is auto-loaded\. Follow its instructions for this session\.\]"#,
        )
    });
    if HEAD.is_match(content) {
        return Ok(Some(typed(content, known)).filter(|text| !text.is_empty()));
    }
    if !content.starts_with(SKILL_INVOCATION_PREFIX) {
        return Err(IsPlain);
    }
    // The instruction is before the skills of a bundle, and after a single skill. A skill can have the mark in it.
    let found = if content.contains(BUNDLE_MARKER) {
        let rest = content.split_once(BUNDLE_USER_INSTRUCTION);
        rest.and_then(|(_, rest)| between(rest, BUNDLE_FIRST_SKILL_BLOCK))
    } else if content.contains(SINGLE_SKILL_MARKER) {
        let rest = content.rsplit_once(SINGLE_SKILL_INSTRUCTION);
        rest.and_then(|(_, rest)| between(rest, RUNTIME_NOTE))
    } else {
        None
    };
    Ok(found)
}

/// The text has no skill in it.
pub(super) struct IsPlain;

/// The name in the first quotes after a start.
fn name<'a>(content: &'a str, start: &str) -> &'a str {
    let rest = content
        .strip_prefix(start)
        .and_then(|rest| rest.split_once('"'));
    rest.map_or("", |(name, _)| name)
}

/// The text of a person after the skills that a channel loads. Without a known start, the last sentence of a skill
/// shows where it ends.
pub(super) fn typed(content: &str, known: &[String]) -> String {
    let starts = known
        .iter()
        .filter(|start| content.starts_with(start.as_str()));
    if let Some(start) = starts.max_by_key(|start| start.len()) {
        return strip(&content[start.len()..]).to_owned();
    }
    let Some((_, rest)) = content.rsplit_once(SKILL_DIR_NOTE_END) else {
        return String::new();
    };
    let blocks = [
        ("[Skill config (", "\n]"),
        ("[Skill setup note: ", "]\n\n"),
        ("[This skill has supporting files", SUPPORTING_FILES_END),
    ];
    let mut rest = rest.trim_start_matches(is_space);
    while let Some((_, end)) = blocks.iter().find(|(start, _)| rest.starts_with(start)) {
        let after = rest.split_once(end).map_or("", |(_, after)| after);
        rest = after.trim_start_matches(is_space);
    }
    strip(rest).to_owned()
}

/// A message with a skill as the person typed it, such as `/work — fix the title`. Another message is `None`.
pub(super) fn describe(content: &str, separator: &str, known: &[String]) -> Option<String> {
    if content.starts_with(AUTO_LOAD_PREFIX) {
        let typed = typed(content, known);
        if typed.is_empty() {
            let name = name(content, AUTO_LOAD_PREFIX);
            return (!name.is_empty()).then(|| format!("/{name}"));
        }
        return Some(one_line(&typed));
    }
    let rest = content.strip_prefix(SKILL_INVOCATION_PREFIX)?;
    let name = strip(name(rest, "\""));
    let slash = if name.starts_with('/') { "" } else { "/" };
    let instruction = instruction(content, known)
        .ok()
        .flatten()
        .unwrap_or_default();
    let instruction = one_line(instruction.split(JOINT).next().unwrap_or_default());
    match (name.is_empty(), instruction.is_empty()) {
        (true, true) => None,
        (true, false) => Some(instruction),
        (false, true) => Some(format!("{slash}{name}")),
        (false, false) => Some(format!("{slash}{name}{separator}{instruction}")),
    }
}
