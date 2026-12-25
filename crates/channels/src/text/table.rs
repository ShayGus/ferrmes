//! Tables of Markdown in a text that is split.
//!
//! A table is a header, a line of dashes and rows. Each place in a text is a number of bytes.

use std::sync::LazyLock;

use fancy_regex::Regex;

use super::split::TextUnit;
use crate::python::{SPACE, strip_start};

/// The line of dashes between the header and the rows.
#[expect(
    clippy::expect_used,
    reason = "the pattern never changes, and each table in a test reads it"
)]
static DASHES: LazyLock<Regex> = LazyLock::new(|| {
    let cell = format!("{SPACE}*:?-+:?{SPACE}*");
    Regex::new(&format!(r"^{SPACE}*\|?{cell}(?:\|{cell})+\|?{SPACE}*$"))
        .expect("the pattern is wrong")
});

pub(super) fn is_row(line: &str) -> bool {
    line.contains('|')
}

fn is_dashes(line: &str) -> bool {
    // Without look-around, a search has no limit that it can reach.
    DASHES.is_match(line).unwrap_or_default()
}

fn first_line(text: &str) -> &str {
    text.split('\n').next().unwrap_or_default()
}

/// The number of the header line of the table that the last line belongs to.
fn header_of_last(lines: &[&str]) -> Option<usize> {
    (1..lines.len())
        .rev()
        .take_while(|&line| is_row(lines[line]))
        .find(|&line| is_dashes(lines[line]) && is_row(lines[line - 1]))
        .map(|line| line - 1)
}

/// If a table goes on from one part of the text to the other.
fn goes_on(head: &str, tail: &str) -> bool {
    let last = head.trim_end_matches('\n').rsplit('\n').next();
    last.is_some_and(is_row) && is_row(first_line(strip_start(tail)))
}

/// Moves a cut inside a row to the start of the row.
pub(super) fn before_row(text: &str, cut: usize) -> usize {
    let (head, tail) = text.split_at(cut);
    match head.rfind('\n') {
        Some(start) if start > 0 && !tail.is_empty() && !tail.starts_with('\n') => {
            let end = cut + first_line(tail).len();
            let lines: Vec<_> = text[..end].split('\n').collect();
            header_of_last(&lines).map_or(cut, |_| start)
        }
        _ => cut,
    }
}

/// Moves a cut inside a table to the start of the table, if the whole table fits into the next part.
pub(super) fn before_table(text: &str, cut: usize, fits: impl Fn(&str) -> bool) -> usize {
    let (head, tail) = text.split_at(cut);
    if !goes_on(head, tail) {
        return cut;
    }
    let mut lines: Vec<_> = head.split('\n').collect();
    let lines_before = lines.len();
    // The line of dashes can come right after the cut.
    lines.push(first_line(strip_start(tail)));
    let Some(header) = header_of_last(&lines).filter(|&header| header > 0) else {
        return cut;
    };
    let start = lines[..header].iter().map(|line| line.len() + 1).sum();
    // A part never ends with a header that has no rows.
    if header + 2 >= lines_before {
        return start;
    }
    let rest = &text[start..];
    let length: usize = rest
        .split_inclusive('\n')
        .take_while(|line| is_row(line))
        .map(str::len)
        .sum();
    if fits(rest[..length].trim_end_matches('\n')) {
        start
    } else {
        cut
    }
}

/// The header and the line of dashes for the next part, if this part ends inside a table.
pub(super) fn header_to_repeat(
    part: &str,
    rest: &str,
    most: usize,
    unit: TextUnit,
) -> Option<String> {
    if !goes_on(part, rest) {
        return None;
    }
    let lines: Vec<_> = part.trim_end_matches('\n').split('\n').collect();
    let header = header_of_last(&lines)?;
    let header = lines[header..=header + 1].join("\n");
    (unit.length(&header) <= most).then_some(header)
}
