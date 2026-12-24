//! A shell command as one short line: without the commands that only prepare something, and without the ends of pipes.

use std::sync::LazyLock;

use regex::Regex;

use crate::python::{is_space, pattern, strip};

/// Commands that show nothing about the work.
const SILENT: [&str; 11] = [
    "cd", "pushd", "popd", "export", "set", "unset", "source", ".", "true", "false", ":",
];

/// Commands at the end of a pipe that only make the output shorter.
const TAILS: [&str; 5] = ["head", "tail", "wc", "sort", "uniq"];

static SETS_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_]\w*="));
static TO_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d*(?:>>?|<)$"));
static TO_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d*(?:>&|<&)\d+$"));
static IS_MARK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"-{2,}|_exit=|(?:^|\s|=)\$[?{]|PIPESTATUS"));

/// The parts of a command that do the work. Without one, it is the whole command.
pub enum Summary {
    Whole(String),
    /// The first part, and the number of the others.
    First(String, usize),
}

/// The short form of a command that is one line.
pub fn summary(line: &str) -> Summary {
    let parts = parts(line);
    if parts.len() <= 1 {
        let text = clean(parts.first().map_or(line, String::as_str));
        return Summary::Whole(if text.is_empty() { line.into() } else { text });
    }
    let mut core = parts.iter().map(|part| clean(part)).filter(|part| {
        !part.is_empty() && !SILENT.contains(&head(part).as_str()) && !is_mark(part)
    });
    match core.next() {
        None => Summary::Whole(line.into()),
        Some(first) => match core.count() {
            0 => Summary::Whole(first),
            count => Summary::First(first, count),
        },
    }
}

/// Each letter with its place, and whether it is in quotes.
fn letters(text: &str) -> impl Iterator<Item = (usize, char, bool)> {
    let mut quote = None;
    let mut before = None;
    text.char_indices().map(move |(place, letter)| {
        let is_quoted = match quote {
            Some(end) => {
                if letter == end && before != Some('\\') {
                    quote = None;
                }
                true
            }
            None if matches!(letter, '\'' | '"') => {
                quote = Some(letter);
                true
            }
            None => false,
        };
        before = Some(letter);
        (place, letter, is_quoted)
    })
}

fn words(part: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    for (_, letter, is_quoted) in letters(part) {
        match words.last_mut() {
            Some(word) if is_quoted || !is_space(letter) => word.push(letter),
            _ => words.push(String::new()),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or_default()
}

fn without_tail(part: &str) -> String {
    let words = words(part);
    let end = words.iter().enumerate().position(|(place, word)| {
        let next = words.get(place + 1).map_or("", |word| name(word));
        word == "|" && TAILS.contains(&next)
    });
    strip(&words[..end.unwrap_or(words.len())].join(" ")).into()
}

/// The commands between `&&`, `||`, `;` and line ends.
fn parts(line: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut is_second = false;
    for (place, letter, is_quoted) in letters(line) {
        let rest = &line[place..];
        if is_second {
            is_second = false;
        } else if !is_quoted && (rest.starts_with("&&") || rest.starts_with("||")) {
            parts.push(String::new());
            is_second = true;
        } else if !is_quoted && matches!(letter, ';' | '\n') {
            parts.push(String::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(letter);
        }
    }
    parts
        .iter()
        .map(|part| without_tail(strip(part)))
        .filter(|part| !part.is_empty())
        .collect()
}

/// The name of the command, after the names that it sets.
fn head(part: &str) -> String {
    let words = words(part);
    let word = words.iter().find(|word| !SETS_NAME.is_match(word));
    word.map_or_else(String::new, |word| name(word).into())
}

/// Leaves out where the output goes.
fn clean(part: &str) -> String {
    let mut kept = Vec::new();
    let mut words = words(part).into_iter();
    while let Some(word) = words.next() {
        if TO_FILE.is_match(&word) {
            words.next();
        } else if !TO_OUTPUT.is_match(&word) {
            kept.push(word);
        }
    }
    strip(&kept.join(" ")).into()
}

/// Whether it is an `echo` that only marks a place in the output.
fn is_mark(part: &str) -> bool {
    let words = words(part);
    let is_echo = words.first().is_some_and(|word| name(word) == "echo");
    is_echo && IS_MARK.is_match(&words[1..].join(" "))
}
