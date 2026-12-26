//! Reserve enough room to close and reopen Telegram's inline entities.

use crate::{TextUnit, split};

/// Read marks in order, ignoring escaped characters, code and link targets.
fn open_styles(text: &str) -> Vec<&str> {
    let token = re!(
        r"(?ms)\\.|```.*?(?:```|\z)|`(?:\\.|[^`\\])*(?:`|\z)|\[(?:\\.|`(?:\\.|[^`\\])*`|[^\]\\`])*\]\((?:\\.|[^)\\])*\)|^(?:\*\*)?>+|\|\||__|[*_~]"
    );
    let mut stack = Vec::new();
    let mut expandable = false;
    for m in token.find_iter(text) {
        let mark = m.as_str();
        if mark.ends_with('>') && mark.starts_with(['*', '>']) {
            expandable |= mark.starts_with("**");
        } else if expandable
            && mark == "||"
            && (text.len() == m.end() || text[m.end()..].starts_with('\n'))
            && stack.last() != Some(&"||")
        {
            expandable = false;
        } else if matches!(mark, "||" | "__" | "*" | "_" | "~") {
            if stack.last() == Some(&mark) {
                stack.pop();
            } else {
                stack.push(mark);
            }
        }
    }
    stack
}

fn carry(parts: &[String]) -> (Vec<String>, bool) {
    let mut prefix = String::new();
    let mut out = Vec::new();
    let mut changed = false;
    for (i, part) in parts.iter().enumerate() {
        let indicator = re!(r" \((\d+)/(\d+)\)$").find(part);
        let mut body = std::mem::take(&mut prefix);
        body.push_str(indicator.map_or(part.as_str(), |m| &part[..m.start()]));
        if i + 1 < parts.len() {
            let slash = body.bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1;
            if slash {
                body.pop();
            }
            let marks = open_styles(&body);
            changed |= slash || !marks.is_empty();
            prefix = marks.concat();
            if slash {
                prefix.push('\\');
            }
            let closes: String = marks.into_iter().rev().collect();
            body.push_str(&closes);
        }
        if let Some(marker) = indicator {
            if body == "```" || body.ends_with("\n```") {
                body.push('\n');
            } else {
                body.push(' ');
            }
            body.push_str(&super::escaped(&marker.as_str()[1..], "()"));
        }
        out.push(body);
    }
    (out, changed)
}

pub(in crate::telegram) fn chunks(text: &str, limit: usize) -> Vec<String> {
    let parts = split(text, limit, TextUnit::Utf16);
    if parts.len() < 2 {
        return parts;
    }
    let (out, changed) = carry(&parts);
    if changed && limit > 20 {
        carry(&split(text, limit - 20, TextUnit::Utf16)).0
    } else {
        out
    }
}

#[derive(Clone, Copy)]
struct Mark {
    text: &'static str,
    chunk: usize,
    position: usize,
}

/// Scan the complete raw reply. Only a *paired* marker can cross a cut.
/// A newline terminates ordinary emphasis and blank lines terminate bold.
fn crossing(parts: &[&str], text: &str) -> Vec<Vec<Mark>> {
    let mut carried = vec![Vec::new(); parts.len()];
    let mut open = Vec::<Mark>::new();
    let mut rest = text;
    for (chunk, &piece) in parts.iter().enumerate() {
        let found = rest.strip_prefix(piece);
        let gap = found.map_or("\n", |after| {
            let end = after.trim_start_matches(crate::python::is_whitespace);
            rest = end;
            &after[..after.len() - end.len()]
        });
        for token in re!(r"(?s)```.*?(?:```|\z)|`[^`\n]*`|\*+|~~|\|\||\n").find_iter(piece) {
            let mut mark = token.as_str();
            if mark.starts_with('`') {
                continue;
            }
            if mark == "\n" {
                let blank = piece[token.end()..].starts_with('\n');
                open.retain(|m| !blank && m.text == "**");
                continue;
            }
            let mut at = token.start();
            if piece[..at]
                .bytes()
                .rev()
                .take_while(|&b| b == b'\\')
                .count()
                % 2
                != 0
            {
                if !mark.starts_with("**") {
                    continue;
                }
                mark = &mark[1..];
                at += 1;
            }
            let stars = mark.starts_with('*');
            let closes = !stars
                || piece[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| !crate::python::is_whitespace(ch));
            let opens = !stars
                || piece[token.end()..]
                    .chars()
                    .next()
                    .is_some_and(|ch| !crate::python::is_whitespace(ch));
            let mut remaining = mark;
            if closes {
                while let Some(previous) = open.last().copied()
                    && let Some(tail) = remaining.strip_prefix(previous.text)
                {
                    open.pop();
                    for gap in &mut carried[previous.chunk..chunk] {
                        gap.push(previous);
                    }
                    remaining = tail;
                }
            }
            if opens && remaining == mark {
                let mut push = |text| {
                    open.push(Mark {
                        text,
                        chunk,
                        position: at,
                    });
                };
                if stars {
                    for _ in 0..mark.len() / 2 {
                        push("**");
                    }
                    if mark.len() % 2 == 1 {
                        push("*");
                    }
                } else if mark == "~~" {
                    push("~~");
                } else {
                    push("||");
                }
            }
        }
        if gap.contains('\n') {
            open.retain(|m| !gap.contains("\n\n") && m.text == "**");
        }
    }
    for marks in &mut carried {
        marks.sort_by_key(|m| (m.chunk, m.position));
    }
    carried
}

fn raw_parts(text: &str, budget: usize) -> (Vec<String>, bool) {
    let raw = split(text, budget, TextUnit::Utf16);
    if raw.len() < 2 {
        return (raw, false);
    }
    let bodies: Vec<_> = raw
        .iter()
        .map(|chunk| {
            re!(r" \(\d+/\d+\)$")
                .find(chunk)
                .map_or(chunk.as_str(), |m| &chunk[..m.start()])
        })
        .collect();
    let plan = crossing(&bodies, text);
    if plan.iter().all(Vec::is_empty) {
        return (raw, false);
    }
    let mut prefix = String::new();
    let mut parts = Vec::new();
    for (part, ((body, marks), source)) in bodies.iter().zip(plan).zip(&raw).enumerate() {
        let mut out = std::mem::take(&mut prefix);
        out.push_str(body);
        if part + 1 < raw.len() {
            for mark in &marks {
                prefix.push_str(mark.text);
            }
            for mark in marks.iter().rev() {
                out.push_str(mark.text);
            }
        }
        out.push_str(&source[body.len()..]);
        parts.push(out);
    }
    (parts, true)
}

pub(in crate::telegram) fn split_edit(text: &str, limit: usize) -> (Vec<String>, usize) {
    let (mut parts, changes) = raw_parts(text, limit);
    let mut budget = if changes {
        limit.saturating_sub(20)
    } else {
        limit
    };
    let mut split_budget = limit;
    for _ in 0..16 {
        split_budget = budget;
        if budget != limit {
            parts = raw_parts(text, budget).0;
        }
        let worst = parts
            .iter()
            .filter(|part| {
                part.encode_utf16().count()
                    + part
                        .chars()
                        .filter(|&ch| super::SPECIAL.contains(ch))
                        .count()
                    > limit
            })
            .map(|part| super::format(part).encode_utf16().count())
            .max()
            .unwrap_or(0);
        if worst <= limit {
            break;
        }
        budget = budget
            .saturating_sub(1)
            .min(budget * limit.saturating_sub(20) / worst)
            .max(1);
    }
    (parts, split_budget)
}

pub(in crate::telegram) fn delivered_prefix(text: &str, budget: usize, count: usize) -> String {
    let mut prefix = String::new();
    for chunk in split(text, budget, TextUnit::Utf16).into_iter().take(count) {
        prefix.push_str(&re!(r" \(\d+/\d+\)$").replace(&chunk, ""));
    }
    prefix
}

pub(in crate::telegram) fn edit_text(text: &str) -> String {
    re!(r"(?m)^``` (\\?\(\d+/\d+\\?\))$")
        .replace_all(&super::format(text), "```\n$1")
        .into_owned()
}
