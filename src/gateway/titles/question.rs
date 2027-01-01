//! What the first message of a chat gives for its title.

use std::sync::LazyLock;

use ferrmes_redact::python::{is_space, lines};
use regex::Regex;

use crate::gateway::text::strip;

/// How much of the message the model reads, in letters.
const LONGEST_INPUT: usize = 1000;
/// The longest title from the message itself, in letters.
const LONGEST_TITLE: usize = 48;

/// The marks around a text that a program put into the message.
const WRAPPERS: [&str; 10] = [
    "command-message",
    "command-name",
    "command-args",
    "local-command-caveat",
    "local-command-stderr",
    "local-command-stdout",
    "task-notification",
    "system-reminder",
    "ide_opened_file",
    "ide_selection",
];
/// How a message starts that the program wrote.
const OF_THE_PROGRAM: [&str; 6] = [
    "[CONTEXT COMPACTION",
    "[CONTEXT SUMMARY]:",
    "[Runtime note:",
    "[System note:",
    "[SYSTEM]",
    "[System: The active model for this chat has changed to ",
];

/// Whether a person wrote the message, and it says more than the names of files.
///
/// Hermes: `is_titleable_user_message`.
pub(super) fn is_titleable(message: &str) -> bool {
    let start = message.trim_start_matches(is_space);
    !start.is_empty()
        && !OF_THE_PROGRAM.iter().any(|words| start.starts_with(words))
        && !unwrap(message).is_empty()
        && !has_only_files(message)
}

/// The title that comes at once.
///
/// Hermes: `derive_title`.
pub(super) fn title(message: &str) -> Option<String> {
    if has_only_files(message) {
        return None;
    }
    let input = for_model(message);
    let line = lines(&input).map(strip).find(|line| !line.is_empty())?;
    let line = join_words(line);
    let Some((end, _)) = line.char_indices().nth(LONGEST_TITLE) else {
        return Some(line);
    };
    let start = &line[..end];
    // A cut in the middle of a word is better than half of the title.
    let words = start
        .rfind(' ')
        .filter(|&space| start[..space].chars().count() > LONGEST_TITLE / 2)
        .map_or(start, |space| &start[..space]);
    let words = words.trim_end_matches([' ', ',', '.', ';', ':', '—', '-']);
    Some(format!("{words}…"))
}

/// The part of the message that the model reads.
///
/// Hermes: `build_title_input`.
pub(super) fn for_model(message: &str) -> String {
    unwrap(message).chars().take(LONGEST_INPUT).collect()
}

/// Whether the part of the message for the model is worth a question. It can start with the words of a program that stood
/// inside a wrapper.
pub(super) fn is_worth_asking(input: &str) -> bool {
    !strip(input).is_empty() && !has_only_files(input)
}

/// `" ".join(text.split())`
pub(super) fn join_words(text: &str) -> String {
    let words = text.split(is_space).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// Hermes: `strip_control_wrappers`.
fn unwrap(message: &str) -> &str {
    let mut text = strip(message);
    // One wrapper can stand inside another one.
    for _ in 0..WRAPPERS.len() * 2 {
        let inner = unwrap_once(text);
        if inner == text {
            break;
        }
        text = inner;
    }
    text
}

fn unwrap_once(text: &str) -> &str {
    let lowered = text.to_lowercase();
    // Another case of a letter can have another length, so the places are in letters.
    let from = |letters: usize| {
        text.char_indices()
            .nth(letters)
            .map_or("", |(place, _)| &text[place..])
    };
    let Some(name) = WRAPPERS.iter().find(|name| {
        let rest = lowered.strip_prefix('<');
        let rest = rest.and_then(|rest| rest.strip_prefix(**name));
        rest.is_some_and(|rest| rest.starts_with('>'))
    }) else {
        return text;
    };
    let (open, close) = (name.len() + "<>".len(), format!("</{name}>"));
    let body = from(open);
    let Some(end) = lowered.find(&close) else {
        return strip(body);
    };
    let end = lowered[..end].chars().count();
    let after = strip(from(end + close.len()));
    if !after.is_empty() {
        return after;
    }
    let length: usize = body.chars().take(end - open).map(char::len_utf8).sum();
    strip(&body[..length])
}

/// Whether the message has nothing but names of files. It reads the text once: a message can have megabytes.
///
/// Hermes: `_attachment_only_opener`.
fn has_only_files(message: &str) -> bool {
    static FILE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r#"^@(?:file|folder):(?:(?:`[^`\n]+`|"[^"\n]+"|'[^'\n]+')(?::\d+(?:-\d+)?)?|[^\s\x1c-\x1f]+)"#,
        )
        .ok()
    });
    let mut rest = without_context(message).trim_start_matches(is_space);
    let mut is_after_word = false;
    while !rest.is_empty() {
        let file = FILE.as_ref().and_then(|file| file.find(rest));
        let Some(file) = file.filter(|_| !is_after_word) else {
            return false;
        };
        let last = file.as_str().chars().next_back();
        let after = &rest[file.end()..];
        rest = after.trim_start_matches(is_space);
        // `user@file:name` is an address and no file.
        is_after_word = rest.len() == after.len()
            && last.is_some_and(|last| last.is_alphanumeric() || ['_', '/'].contains(&last));
    }
    true
}

/// The message without the content of the files that it names.
fn without_context(message: &str) -> &str {
    const MARKS: [&str; 2] = [
        "\n--- Context Warnings ---\n",
        "\n--- Attached Context ---\n",
    ];
    let place = MARKS.iter().filter_map(|mark| message.find(mark)).min();
    place.map_or(message, |place| message[..place].trim_end_matches('\n'))
}
