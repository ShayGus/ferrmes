//! Cuts a large rich message into parts that Telegram takes (`rich_parts.py` of Hermes).
//!
//! A part ends between two blocks. A block of code, a table or a `<details>` that is larger than one message is cut
//! between its lines, and the next part repeats its start.

use super::{
    rich::{closes_fence, fence_of},
    rich_send::fits,
};
use crate::gateway::{
    access::app_text::DASHES,
    delivery::python_text::lines,
    pattern::Pattern,
    python::{is_space, strip},
    rules::{Rule, macros::plain},
};

pub(super) const BETWEEN: &str = "\n\n";
const DETAILS_END: &str = "</details>";

static DETAILS_OPEN: Pattern = Pattern::new(r"<details\b", "i");
static DETAILS_CLOSE: Pattern = Pattern::new(r"</details\s*>", "i");
static SUMMARY_END: Pattern = Pattern::new(r"</summary\s*>", "i");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.rich_parts:split_rich_parts",
        &[],
        |call, content: String, limit: i64| split(&content, limit)
    ),
    plain!(
        "plugins.platforms.telegram.rich_parts:_fitting_parts",
        &[".adapter.RICH_MESSAGE_MAX_CHARS"],
        |call, content: String| fitting(&content, call.need(".adapter.RICH_MESSAGE_MAX_CHARS")?)
    ),
];

#[derive(Clone, Copy)]
enum Kind {
    Fence,
    Details,
    Table,
    Paragraph,
}

/// The number of letters, as Telegram counts a rich message.
fn size(text: &str) -> i64 {
    i64::try_from(text.chars().count()).unwrap_or(i64::MAX)
}

fn is_row(line: &str) -> bool {
    line.trim_start_matches(is_space).starts_with('|')
}

/// Whether a table begins here. Its first row can have no `|` at the ends.
fn starts_table(lines: &[&str]) -> bool {
    is_row(lines[0])
        || (lines[0].contains('|')
            && lines
                .get(1)
                .is_some_and(|line| DASHES.fits_at(line, 0).is_some()))
}

fn starts_details(line: &str) -> bool {
    let line = line.trim_start_matches(is_space).as_bytes();
    line.get(..8)
        .is_some_and(|start| start.eq_ignore_ascii_case(b"<details"))
}

/// The blocks of a text, without the empty lines between them.
fn blocks<'l, 't>(mut lines: &'l [&'t str]) -> Vec<(Kind, &'l [&'t str])> {
    let mut blocks = Vec::new();
    while let Some(line) = lines.first() {
        if strip(line).is_empty() {
            lines = &lines[1..];
            continue;
        }
        let (kind, count) = if let Some(fence) = fence_of(line) {
            let end = lines[1..].iter().position(|line| closes_fence(line, fence));
            (Kind::Fence, end.map_or(lines.len(), |end| end + 2))
        } else if starts_details(line) {
            let mut depth = 0;
            let end = lines.iter().position(|line| {
                depth += DETAILS_OPEN.all(line).count();
                depth = depth.saturating_sub(DETAILS_CLOSE.all(line).count());
                depth == 0
            });
            (Kind::Details, end.map_or(lines.len(), |end| end + 1))
        } else if starts_table(lines) {
            let has_borders = is_row(line);
            let is_part = |line: &&&str| {
                !strip(line).is_empty() && (is_row(line) || (!has_borders && line.contains('|')))
            };
            (Kind::Table, lines.iter().take_while(is_part).count())
        } else {
            let ends = |index: &usize| {
                let line = lines[*index];
                strip(line).is_empty()
                    || fence_of(line).is_some()
                    || starts_details(line)
                    || starts_table(&lines[*index..])
            };
            (
                Kind::Paragraph,
                (1..lines.len()).find(ends).unwrap_or(lines.len()),
            )
        };
        let (block, rest) = lines.split_at(count);
        blocks.push((kind, block));
        lines = rest;
    }
    blocks
}

/// Groups of lines that fit into the limit. A line that is too long is cut.
fn groups(lines: &[&str], limit: i64) -> Vec<String> {
    let (mut groups, mut current, mut used) = (Vec::new(), Vec::new(), 0);
    for line in lines {
        let length = size(line);
        if (length > limit || used + 1 + length > limit) && !current.is_empty() {
            groups.push(std::mem::take(&mut current).join("\n"));
            used = 0;
        }
        if length > limit {
            let letters: Vec<char> = line.chars().collect();
            let most = usize::try_from(limit).unwrap_or(0).max(1);
            groups.extend(
                letters
                    .chunks(most)
                    .map(|part| part.iter().collect::<String>()),
            );
            tracing::warn!(
                "Telegram rich part: a {length}-char line exceeds the {limit}-char cap; cut mid-line"
            );
            continue;
        }
        current.push(*line);
        used += length + i64::from(used > 0);
    }
    if !current.is_empty() {
        groups.push(current.join("\n"));
    }
    groups
}

/// The parts of a block of code. Each one is a block of its own with the same language.
fn split_fence(block: &[&str], limit: i64) -> Vec<String> {
    let fence = fence_of(block[0]).unwrap_or("```");
    let start = block[0].trim_end_matches(is_space);
    let (mut body, mut end) = (&block[1..], String::new());
    if let Some((last, rest)) = body.split_last()
        && closes_fence(last, fence)
    {
        body = rest;
        end = format!("\n{fence}");
    }
    let room = limit - size(start) - size(&end) - 2;
    if room < 1 {
        let limit = usize::try_from(limit).unwrap_or(0);
        return vec![block.join("\n").chars().take(limit).collect()];
    }
    let parts = groups(body, room);
    parts
        .iter()
        .map(|part| format!("{start}\n{part}{end}"))
        .collect()
}

/// The parts of a table. Each one has the head of the table.
fn split_table(block: &[&str], limit: i64) -> Vec<String> {
    let (head, rows) = block.split_at(if block.len() > 2 { 2 } else { 1 });
    let head = head.join("\n");
    let room = limit - size(&head) - 1;
    if room < 1 || rows.is_empty() {
        return groups(block, limit);
    }
    groups(rows, room)
        .iter()
        .map(|rows| format!("{head}\n{rows}"))
        .collect()
}

/// The parts of a `<details>`. Each one has its summary. `None` when there is no place for a safe cut.
fn split_details(block: &[&str], limit: i64) -> Option<Vec<String>> {
    let text = block.join("\n");
    let head_end = SUMMARY_END.find(&text)?.end;
    let end = text
        .trim_end_matches(is_space)
        .len()
        .checked_sub(DETAILS_END.len())?;
    let is_end = |end: &str| end.eq_ignore_ascii_case(DETAILS_END);
    text.get(end..end + DETAILS_END.len())
        .filter(|end| is_end(end))?;
    let (head, body) = (
        &text[..head_end],
        text.get(head_end..end).unwrap_or_default(),
    );
    if DETAILS_OPEN.is_in(&head[head.chars().next().map_or(0, char::len_utf8)..]) {
        return None;
    }
    let body = body.trim_matches('\n');
    let room = limit - size(head) - 4 - size(DETAILS_END);
    if room < 64 || strip(body).is_empty() {
        return None;
    }
    let parts = split(body, room);
    Some(
        parts
            .iter()
            .map(|part| format!("{head}\n\n{part}\n\n{DETAILS_END}"))
            .collect(),
    )
}

fn fit(kind: Kind, block: &[&str], limit: i64) -> Vec<String> {
    let text = block.join("\n");
    if size(&text) <= limit {
        return vec![text];
    }
    match kind {
        Kind::Fence => split_fence(block, limit),
        Kind::Table => split_table(block, limit),
        Kind::Details => split_details(block, limit).unwrap_or_else(|| groups(block, limit)),
        Kind::Paragraph => groups(block, limit),
    }
}

/// Whether each `<details>` has its end.
fn has_whole_details(text: &str) -> bool {
    DETAILS_OPEN.all(text).count() == DETAILS_CLOSE.all(text).count()
}

/// The parts of a text, each not longer than the limit.
pub(super) fn split(text: &str, limit: i64) -> Vec<String> {
    if limit <= 0 || size(text) <= limit {
        return vec![text.to_owned()];
    }
    let blocks_of_text = lines(text);
    let pieces = blocks(&blocks_of_text)
        .into_iter()
        .flat_map(|(kind, block)| fit(kind, block, limit));
    let (mut parts, mut current, mut used) = (Vec::new(), Vec::new(), 0);
    for piece in pieces {
        let length = size(&piece);
        if !current.is_empty() && used + 2 + length > limit {
            parts.push(std::mem::take(&mut current).join(BETWEEN));
            used = 0;
        }
        used += length + if current.is_empty() { 0 } else { 2 };
        current.push(piece);
    }
    if !current.is_empty() {
        parts.push(current.join(BETWEEN));
    }
    parts
}

/// The parts that also fit after Telegram's own signs are in them, or `None` when one message is enough or when a part
/// would show a `<details>` as text.
pub(super) fn fitting(text: &str, most: i64) -> Option<Vec<String>> {
    let mut limits = [most, most * 7 / 8, most * 3 / 4].into_iter();
    let parts = limits.find_map(|limit| {
        let parts = split(text, limit);
        parts.iter().all(|part| fits(part, most)).then_some(parts)
    })?;
    let is_whole = !has_whole_details(text) || parts.iter().all(|part| has_whole_details(part));
    (parts.len() > 1 && is_whole).then_some(parts)
}
