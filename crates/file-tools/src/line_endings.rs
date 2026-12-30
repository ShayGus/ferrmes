//! Keeps the line endings of a file in an edit (`tools/builtin/files/models.py`).
//!
//! An edit writes the whole file back. Only the lines that it changes may get another end.

use crate::{
    difflib::{Opcode, SequenceMatcher, Tag},
    python::{first_chars, strip},
};

/// Matching is quadratic. Past this many lines, the lines pair by their place.
const LINE_MATCH_LIMIT: usize = 20_000;

/// `_detect_line_ending`: the ending of a file, from its first 4096 characters. Nothing for a text with one line.
pub(crate) fn detect(sample: &str) -> Option<&'static str> {
    let head = first_chars(sample, 4096);
    if head.contains("\r\n") {
        Some("\r\n")
    } else if head.contains('\n') {
        Some("\n")
    } else {
        None
    }
}

/// `_normalize_line_endings`: each CRLF, lone CR and LF becomes `target`.
pub(crate) fn normalize(text: &str, target: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if target == "\n" {
        text
    } else {
        text.replace('\n', target)
    }
}

/// `_split_line_ending`. A lone CR is content, because the output of a progress bar has it in a line.
fn split_ending(line: &str) -> (&str, &str) {
    let body = line
        .strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line);
    line.split_at(body.len())
}

fn split_lines(text: &str) -> Vec<(&str, &str)> {
    text.split_inclusive('\n').map(split_ending).collect()
}

/// `_keep_untouched_line_endings`: `edited` with the endings that its lines have in `original`. `kept` gives for each
/// line of `edited` the line of `original` that it keeps, where the caller knows that.
fn keep_untouched(
    original: &str,
    edited: &str,
    fallback: Option<&str>,
    kept: Option<&[Option<usize>]>,
) -> String {
    let (old, new) = (split_lines(original), split_lines(edited));
    if let Some(kept) = kept
        && kept.len() == new.len()
        && kept.iter().zip(&new).all(|(place, line)| {
            place.is_none_or(|at| old.get(at).is_some_and(|old| strip(old.0) == strip(line.0)))
        })
    {
        return keep_paired(&old, &new, kept, fallback);
    }
    let same = |(old, new): &(&(&str, &str), &(&str, &str))| old.0 == new.0;
    let head = old.iter().zip(&new).take_while(same).count();
    let rest = old[head..].iter().rev().zip(new[head..].iter().rev());
    let tail = rest.take_while(same).count();
    let (old_end, new_end) = (old.len() - tail, new.len() - tail);

    let equal = |old, new| {
        Pairing::Matched(Opcode {
            tag: Tag::Equal,
            old,
            new,
        })
    };
    let mut blocks = vec![equal((0, head), (0, head))];
    let by_place = Pairing::ByPlace((head, old_end), (head, new_end));
    if old_end.max(new_end) - head > LINE_MATCH_LIMIT {
        blocks.push(by_place);
    } else {
        let bodies = |lines: &[(&'_ str, &str)]| -> Vec<String> {
            lines.iter().map(|line| line.0.to_owned()).collect()
        };
        let (old_span, new_span) = (bodies(&old[head..old_end]), bodies(&new[head..new_end]));
        let codes = SequenceMatcher::new(&old_span, &new_span).opcodes();
        let is_equal = |code: &&Opcode| code.tag == Tag::Equal;
        let matched: usize = codes
            .iter()
            .filter(is_equal)
            .map(|code| code.old.1 - code.old.0)
            .sum();
        let in_place = old_span
            .iter()
            .zip(&new_span)
            .filter(|(old, new)| old == new)
            .count();
        // Repeated lines can pair a new line with a removed one. An edit line for line is read by place instead.
        if old_span.len() == new_span.len() && in_place >= matched {
            blocks.push(by_place);
        } else {
            blocks.extend(codes.into_iter().map(|code| {
                Pairing::Matched(Opcode {
                    tag: code.tag,
                    old: (code.old.0 + head, code.old.1 + head),
                    new: (code.new.0 + head, code.new.1 + head),
                })
            }));
        }
    }
    blocks.push(equal((old_end, old.len()), (new_end, new.len())));

    let ending_near = |at: usize| {
        let near = [Some(at), at.checked_sub(1)].into_iter().flatten();
        near.filter_map(|at| old.get(at))
            .map(|line| line.1)
            .find(|ending| !ending.is_empty())
            .or(fallback)
            .unwrap_or("")
    };
    let mut out = String::with_capacity(edited.len());
    for block in blocks {
        let (is_equal, is_by_place, old_range, new_range) = match block {
            Pairing::Matched(code) => (code.tag == Tag::Equal, false, code.old, code.new),
            Pairing::ByPlace(old, new) => (false, true, old, new),
        };
        for (offset, &(body, ending)) in new[new_range.0..new_range.1].iter().enumerate() {
            let at = old_range.0 + offset;
            let is_same_line = is_equal || is_by_place && at < old_range.1 && old[at].0 == body;
            out.push_str(body);
            // A line that got or lost its last line break was edited there, even if its text is the same.
            if is_same_line && old[at].1.is_empty() == ending.is_empty() {
                out.push_str(old[at].1);
            } else if !ending.is_empty() {
                let near = if is_equal {
                    Some(at)
                } else if is_by_place {
                    // An empty range at the start has no line before it, as the index -1 in Python.
                    old_range.1.checked_sub(1).map(|last| at.min(last))
                } else {
                    Some(old_range.0)
                };
                let found = near.map_or(fallback.unwrap_or(""), ending_near);
                out.push_str(if found.is_empty() { ending } else { found });
            }
        }
    }
    out
}

enum Pairing {
    Matched(Opcode),
    ByPlace((usize, usize), (usize, usize)),
}

/// `_keep_paired_line_endings`: a kept line keeps its bytes. The other lines take the endings of the lines that were
/// removed at their place, in order.
fn keep_paired(
    old: &[(&str, &str)],
    new: &[(&str, &str)],
    kept: &[Option<usize>],
    fallback: Option<&str>,
) -> String {
    let mut out = String::new();
    let (mut after, mut landed) = (0, 0);
    let mut anchors = kept.iter().flatten().copied();
    let mut gap_end = anchors.next().unwrap_or(old.len());
    for (&(body, ending), &place) in new.iter().zip(kept) {
        if let Some(at) = place {
            gap_end = anchors.next().unwrap_or(old.len());
            (after, landed) = (at + 1, 0);
            out.push_str(old[at].0);
        } else {
            out.push_str(body);
        }
        match place {
            Some(at) if old[at].1.is_empty() == ending.is_empty() => out.push_str(old[at].1),
            _ if !ending.is_empty() => {
                let last = after.max(gap_end.saturating_sub(1));
                let near = place.unwrap_or_else(|| last.min(after + landed));
                let nearest = [Some(near), near.checked_sub(1)].into_iter().flatten();
                let mut endings = nearest.filter_map(|at| old.get(at)).map(|line| line.1);
                let found = endings.find(|ending| !ending.is_empty());
                let fallback = fallback.filter(|ending| !ending.is_empty());
                out.push_str(found.or(fallback).unwrap_or(ending));
            }
            _ => {}
        }
        landed += usize::from(place.is_none());
    }
    out
}

/// `_ending_of_line_at`: the ending of the line at `index`, or of the last ended line before it.
pub(crate) fn of_line_at(text: &str, index: usize) -> Option<&'static str> {
    let line_feed = text[index..]
        .find('\n')
        .map(|at| index + at)
        .or_else(|| text[..index].rfind('\n'))?;
    Some(if text[..line_feed].ends_with('\r') {
        "\r\n"
    } else {
        "\n"
    })
}

/// `_with_local_line_endings`: `replacement` as it goes over `content[start..end]`. The lines that it keeps have their
/// ending, and new lines take the one of the line that they replace.
pub(crate) fn with_local(
    content: &str,
    start: usize,
    end: usize,
    replacement: &str,
    kept: Option<&[Option<usize>]>,
) -> String {
    if end > start && content[..end].ends_with('\r') && content[end..].starts_with('\n') {
        // The span ends in the middle of a CRLF, so the whole ending decides.
        let mut whole = with_local(content, start, end + 1, &format!("{replacement}\n"), kept);
        whole.pop();
        return whole;
    }
    if kept.is_none() && !replacement.contains('\n') {
        return replacement.to_owned();
    }
    let mut region = content[start..end].to_owned();
    if !region.ends_with('\n')
        && let Some(line_feed) = content[end..].find('\n')
    {
        // The last line of the match keeps its ending in the file, so it pairs with that one.
        region.push_str(if content[end..end + line_feed].ends_with('\r') {
            "\r\n"
        } else {
            "\n"
        });
    }
    let fallback = of_line_at(content, start.max(last_character(content, end)));
    keep_untouched(&region, replacement, fallback, kept)
}

/// The place of the character before `end`. Python counts characters, so `end - 1` is always one.
fn last_character(content: &str, end: usize) -> usize {
    content[..end]
        .char_indices()
        .next_back()
        .map_or(0, |(at, _)| at)
}
