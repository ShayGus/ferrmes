//! Finds the texts in a command that no shell runs: the bodies of heredocs for a program like `cat` or `python3`.
//!
//! The rules and the patterns are copied from `approval/detection/shell_heredoc.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`). A body that is not surely harmless stays in the command, so a check still sees it.

use std::ops::Range;

use crate::text::{Pattern, is_python_space};

/// A program that takes the body as its own text, after the names of variables and a wrapper such as `timeout 600`.
static READER: Pattern = Pattern::new(concat!(
    r"(?i)^\s*(?:[A-Z_][A-Z0-9_]*=\S+\s+)*(?:env\s+)?",
    r"(?:(?:[A-Za-z0-9_./-]+/)?(?:",
    r"timeout(?:\s+(?:-[sk]\s*[\w.]+|--(?:signal|kill-after)=[\w.]+|--?[a-z][-a-z]*))*",
    r"\s+\d+(?:\.\d+)?[smhd]?",
    r"|nice(?:\s+-n\s*-?\d+|\s+-\d+)?|nohup|stdbuf(?:\s+-[ioe]\s*[0-9LKMG]+)*",
    r"|ionice(?:\s+-[cn]\s*\d+)*)\s+)*",
    r"(?:[A-Za-z0-9_./-]+/)?(?:python(?:3(?:\.\d+)*)?|osascript|cat)(?:\s|\z)",
));
/// Strict variant (`mask_code_consumers=False`): only `cat`, never `python` or `osascript`.
static STRICT_READER: Pattern = Pattern::new(concat!(
    r"(?i)^\s*(?:[A-Z_][A-Z0-9_]*=\S+\s+)*(?:env\s+)?",
    r"(?:(?:[A-Za-z0-9_./-]+/)?(?:",
    r"timeout(?:\s+(?:-[sk]\s*[\w.]+|--(?:signal|kill-after)=[\w.]+|--?[a-z][-a-z]*))*",
    r"\s+\d+(?:\.\d+)?[smhd]?",
    r"|nice(?:\s+-n\s*-?\d+|\s+-\d+)?|nohup|stdbuf(?:\s+-[ioe]\s*[0-9LKMG]+)*",
    r"|ionice(?:\s+-[cn]\s*\d+)*)\s+)*",
    r"(?:[A-Za-z0-9_./-]+/)?cat(?:\s|\z)",
));
/// Programs that show or count a text and never run it.
static FILTER: Pattern =
    Pattern::new(r"^\s*(?:grep|egrep|fgrep|head|tail|uniq|wc|cut|tr|column|jq|cat)(?:\s|\z)");
const RUNS_CODE: [&str; 8] = ["$(", "`", "<(", ">(", "(", ")", "{", "}"];

/// One `<<` with its closing word.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Opener {
    at: usize,
    word: Vec<char>,
    strips_tabs: bool,
    is_quoted: bool,
}

/// One line of commands.
#[derive(Debug, Default)]
struct Unit {
    end: usize,
    openers: Vec<Opener>,
    has_unknown: bool,
    /// The position and the length of each `;`, `|`, `|&`, `||`, `&` and `&&`, and whether it is a pipe.
    operators: Vec<(usize, usize, bool)>,
}

/// Replaces each harmless body by empty lines (`mask_code_consumers=True`).
pub(crate) fn hide_harmless_bodies(command: &str) -> String {
    hide_bodies(command, true)
}

/// Replaces only data-consumer (`cat`) heredoc bodies by empty lines (`mask_code_consumers=False`).
pub(crate) fn hide_harmless_bodies_strict(command: &str) -> String {
    hide_bodies(command, false)
}

fn hide_bodies(command: &str, mask_code_consumers: bool) -> String {
    if !command.contains("<<") {
        return command.to_owned();
    }
    let letters: Vec<char> = command.chars().collect();
    let mut text = String::with_capacity(command.len());
    let mut done = 0;
    for body in harmless_bodies(&letters, mask_code_consumers) {
        text.extend(&letters[done..body.start]);
        text.extend(
            letters[body.clone()]
                .iter()
                .filter(|letter| **letter == '\n'),
        );
        done = body.end;
    }
    text.extend(&letters[done..]);
    text
}

/// Yields `(unit_line, body_text)` for each terminated heredoc in `command` (`iter_heredoc_bodies`).
pub(crate) fn iter_heredoc_bodies(command: &str) -> Vec<(String, String)> {
    if !command.contains("<<") {
        return Vec::new();
    }
    let letters: Vec<char> = command.chars().collect();
    let Some(last_opener) = (0..letters.len())
        .rev()
        .find(|at| starts_with(&letters, *at, "<<"))
    else {
        return Vec::new();
    };
    let mut results = Vec::new();
    let mut start = 0;
    while start <= last_opener {
        let unit = read_unit(&letters, start);
        if unit.has_unknown {
            break;
        }
        if unit.openers.is_empty() {
            if unit.end >= letters.len() {
                break;
            }
            start = unit.end + 1;
            continue;
        }
        if unit.end >= letters.len() {
            break;
        }
        let unit_text: String = letters[start..unit.end].iter().collect();
        let mut cursor = unit.end + 1;
        for opener in &unit.openers {
            let Some((body_end_pos, next_cursor)) = body_span(&letters, cursor, opener) else {
                return results;
            };
            let body_text: String = letters[cursor..body_end_pos].iter().collect();
            results.push((unit_text.clone(), body_text));
            cursor = next_cursor;
        }
        start = cursor;
    }
    results
}

/// The bodies with their closing lines. Nothing when one `<<` is unclear, because then no part is sure.
fn harmless_bodies(command: &[char], mask_code_consumers: bool) -> Vec<Range<usize>> {
    let Some(last_opener) = (0..command.len())
        .rev()
        .find(|at| starts_with(command, *at, "<<"))
    else {
        return Vec::new();
    };
    let mut bodies = Vec::new();
    let mut start = 0;
    while start <= last_opener {
        let unit = read_unit(command, start);
        if unit.has_unknown {
            return Vec::new();
        }
        if unit.openers.is_empty() {
            if unit.end >= command.len() {
                break;
            }
            start = unit.end + 1;
            continue;
        }
        if unit.end >= command.len() {
            return Vec::new();
        }
        let mut cursor = unit.end + 1;
        let mut found = Vec::new();
        for opener in &unit.openers {
            let Some((_, end)) = body_span(command, cursor, opener) else {
                return Vec::new();
            };
            found.push(cursor..end);
            cursor = end;
        }
        let shown = hide_quotes(&command[start..unit.end]);
        let is_plain = unit.openers.iter().all(|opener| opener.is_quoted)
            && !RUNS_CODE.iter().any(|sign| shown.contains(sign));
        if is_plain && goes_to_reader(command, start, &unit, mask_code_consumers) {
            bodies.extend(found);
        }
        start = cursor;
    }
    bodies
}

fn starts_with(command: &[char], at: usize, text: &str) -> bool {
    let mut letters = command.get(at..).unwrap_or_default().iter();
    text.chars().all(|letter| letters.next() == Some(&letter))
}

/// Empties each quoted text, but keeps one that runs a command.
fn hide_quotes(command: &[char]) -> String {
    let mut text = String::new();
    let mut cursor = 0;
    while let Some(&letter) = command.get(cursor) {
        let end = match letter {
            '\'' => command[cursor + 1..]
                .iter()
                .position(|letter| *letter == '\'')
                .map_or(cursor, |length| cursor + length + 2),
            '"' | '`' => span_end(command, cursor, letter),
            _ => cursor + 1,
        };
        let part = &command[cursor..end];
        if letter == '\'' || letter == '"' {
            if part.last() != Some(&letter) {
                text.extend(&command[cursor..]);
                break;
            }
            let part: String = part.iter().collect();
            if letter == '"' && (part.contains("$(") || part.contains('`')) {
                text.push_str(&part);
            } else {
                text.extend([letter, letter]);
            }
        } else {
            text.extend(part);
        }
        cursor = end;
    }
    text
}

fn span_end(command: &[char], cursor: usize, closer: char) -> usize {
    let mut end = cursor + 1;
    while let Some(&letter) = command.get(end) {
        if letter == closer {
            return end + 1;
        }
        end += if letter == '\\' && end + 1 < command.len() {
            2
        } else {
            1
        };
    }
    end
}

/// Reads the closing word after `<<`. The second value is the position after it.
fn read_opener(command: &[char], at: usize) -> Option<(Opener, usize)> {
    let strips_tabs = command.get(at + 2) == Some(&'-');
    let mut cursor = at + if strips_tabs { 3 } else { 2 };
    while matches!(command.get(cursor), Some(' ' | '\t')) {
        cursor += 1;
    }
    let mut word = Vec::new();
    let mut is_quoted = false;
    while let Some(&letter) = command.get(cursor) {
        if is_python_space(letter) || ";&|<>()".contains(letter) {
            break;
        }
        match letter {
            // `$'E'` ends at `E` in bash, and the two readings must not differ.
            '$' => return None,
            '\\' => {
                let next = *command.get(cursor + 1)?;
                if matches!(next, '\r' | '\n') {
                    return None;
                }
                is_quoted = true;
                word.push(next);
                cursor += 2;
            }
            '\'' | '"' => {
                is_quoted = true;
                cursor = read_quoted(command, cursor + 1, letter, &mut word)?;
            }
            _ => {
                word.push(letter);
                cursor += 1;
            }
        }
    }
    if word.is_empty() && !is_quoted {
        return None;
    }
    let opener = Opener {
        at,
        word,
        strips_tabs,
        is_quoted,
    };
    Some((opener, cursor))
}

fn read_quoted(
    command: &[char],
    mut cursor: usize,
    quote: char,
    word: &mut Vec<char>,
) -> Option<usize> {
    loop {
        let mut letter = *command.get(cursor)?;
        if letter == quote {
            return Some(cursor + 1);
        }
        if matches!(letter, '\r' | '\n') {
            return None;
        }
        if quote == '"' && letter == '\\' {
            let next = *command.get(cursor + 1)?;
            if "$`\"\\\n".contains(next) {
                cursor += 1;
                letter = next;
            }
        }
        word.push(letter);
        cursor += 1;
    }
}

fn read_unit(command: &[char], start: usize) -> Unit {
    let mut unit = Unit::default();
    let mut cursor = start;
    let mut quote = None;
    let mut is_comment = false;
    while let Some(&letter) = command.get(cursor) {
        if letter == '\n' && (is_comment || quote.is_none()) {
            break;
        }
        let is_escape =
            letter == '\\' && quote != Some('\'') && !is_comment && cursor + 1 < command.len();
        if is_comment || quote.is_some() || is_escape {
            if quote == Some(letter) {
                quote = None;
            }
            cursor += if is_escape { 2 } else { 1 };
        } else if matches!(letter, '\'' | '"' | '`') {
            quote = Some(letter);
            cursor += 1;
        } else if letter == '#' && starts_word(command, start, cursor) {
            is_comment = true;
            cursor += 1;
        } else if starts_with(command, cursor, "<<<") {
            cursor += 3;
        } else if starts_with(command, cursor, "<<") {
            if let Some((opener, end)) = read_opener(command, cursor) {
                unit.openers.push(opener);
                cursor = end;
            } else {
                unit.has_unknown = true;
                cursor += 2;
            }
        } else if let Some((length, is_pipe)) = operator(command, cursor) {
            unit.operators.push((cursor, length, is_pipe));
            cursor += length;
        } else {
            cursor += 1;
        }
    }
    unit.end = cursor;
    unit
}

fn starts_word(command: &[char], start: usize, at: usize) -> bool {
    at == start
        || at.checked_sub(1).is_some_and(|before| {
            let before = command[before];
            is_python_space(before) || ";&|()".contains(before)
        })
}

/// The length of the operator, and whether it is a pipe. The `&` of `2>&1` and `&>` is none.
fn operator(command: &[char], at: usize) -> Option<(usize, bool)> {
    let next = command.get(at + 1);
    match command[at] {
        ';' => Some((1, false)),
        '|' => match next {
            Some('|') => Some((2, false)),
            Some('&') => Some((2, true)),
            _ => Some((1, true)),
        },
        '&' => {
            let is_redirect = at
                .checked_sub(1)
                // Python looks for the empty text in `<>` at the start of a command, and finds it.
                .is_none_or(|before| matches!(command[before], '<' | '>'))
                || next == Some(&'>');
            (!is_redirect).then_some(if next == Some(&'&') {
                (2, false)
            } else {
                (1, false)
            })
        }
        _ => None,
    }
}

/// Whether a program from the list gets the first body, and only filters come after it.
fn goes_to_reader(command: &[char], start: usize, unit: &Unit, mask_code_consumers: bool) -> bool {
    let Some(first) = unit.openers.first().map(|opener| opener.at) else {
        return false;
    };
    let owner = unit
        .operators
        .iter()
        .filter(|(at, ..)| *at < first)
        .map(|(at, length, _)| at + length)
        .next_back()
        .unwrap_or(start);
    let after: Vec<_> = unit
        .operators
        .iter()
        .filter(|(at, ..)| *at > first)
        .collect();
    let ends = after
        .iter()
        .map(|(at, ..)| *at)
        .chain([unit.end])
        .collect::<Vec<_>>();
    let reader = if mask_code_consumers {
        &READER
    } else {
        &STRICT_READER
    };
    after.iter().all(|(.., is_pipe)| *is_pipe)
        && reader.is_match(&hide_quotes(&command[owner..ends[0]]))
        && after.iter().zip(&ends[1..]).all(|((at, length, _), end)| {
            FILTER.is_match(&hide_quotes(&command[at + length..*end]))
        })
}

/// Returns `(start_of_closing_line, position_after_closing_line)` for a heredoc body.
fn body_span(command: &[char], start: usize, opener: &Opener) -> Option<(usize, usize)> {
    let mut cursor = start;
    loop {
        let line_start = cursor;
        let rest = command.get(cursor..).unwrap_or_default();
        let length = rest.iter().position(|letter| *letter == '\n');
        let mut line = &rest[..length.unwrap_or(rest.len())];
        line = line.strip_suffix(&['\r']).unwrap_or(line);
        if opener.strips_tabs {
            while let Some(rest) = line.strip_prefix(&['\t']) {
                line = rest;
            }
        }
        cursor += length.map_or(rest.len(), |length| length + 1);
        if line == opener.word {
            return Some((line_start, cursor));
        }
        length?;
    }
}
