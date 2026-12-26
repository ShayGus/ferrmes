//! Code can span lines and come in arbitrary-width backtick pairs. Index
//! each possible closer once, including in drafts with an unfinished fence.

use std::{collections::HashMap, ops::Range};

use crate::python::strip;

fn marker(line: &str) -> Option<(usize, &str)> {
    let hit = re!(r"^[ \t]*(?:(?:>[ \t]*|[-+*][ \t]+|\d+[.)][ \t]+))*(`{3,}|~{3,})")
        .captures(line)?
        .get(1)?;
    Some((hit.start(), hit.as_str()))
}

fn closer(line: &str) -> Option<&str> {
    let (at, run) = marker(line)?;
    strip(&line[at + run.len()..]).is_empty().then_some(run)
}

fn opening(line: &str, widest: usize) -> Option<(usize, &str)> {
    if let Some((at, run)) = marker(line)
        && (!run.starts_with('`') || !line[at + run.len()..].contains('`'))
    {
        return Some((at, run));
    }
    let at = line.find("```")?;
    let rest = &line[at..];
    let label = rest.trim_start_matches('`');
    let width = rest.len() - label.len();
    (width <= widest
        && !label.trim_end().contains('`')
        && !label.trim_end().contains(char::is_whitespace))
    .then_some((at, &rest[..width]))
}

fn containers(mut prefix: &str, previous: &str) -> Vec<usize> {
    let mut result = Vec::new();
    while let Some(m) = re!(r"^[ \t]*(?:>[ \t]?|(?:[-+*]|\d+[.)])[ \t]+)").find(prefix) {
        result.push(if m.as_str().contains('>') {
            0
        } else {
            columns(m.as_str())
        });
        prefix = &prefix[m.end()..];
    }
    if result.is_empty()
        && let Some(item) = re!(r"^[ \t]*(?:[-+*]|\d{1,9}[.)])(?:[ \t]+|$)").find(previous)
        && prefix.trim().is_empty()
    {
        let width = if item.end() == previous.len() {
            columns(item.as_str().trim_end()) + 1
        } else {
            columns(item.as_str())
        };
        if columns(prefix) >= width {
            result.push(width);
        }
    }
    result
}

fn columns(s: &str) -> usize {
    s.bytes()
        .fold(0, |n, c| if c == b'\t' { n + 4 - n % 4 } else { n + 1 })
}

fn continuation<'a>(mut line: &'a str, layout: &[usize]) -> Option<&'a str> {
    for &need in layout {
        if need == 0 {
            line = &line[re!(r"^ {0,3}> ?").find(line)?.end()..];
        } else if !line.trim().is_empty() {
            let mut indent = 0;
            while indent < need {
                match line.as_bytes().first()? {
                    b' ' => indent += 1,
                    b'\t' => indent += 4 - indent % 4,
                    _ => return None,
                }
                line = &line[1..];
            }
        }
    }
    Some(line)
}

fn blocks(text: &str) -> Vec<Range<usize>> {
    let lines: Vec<_> = text.split('\n').collect();
    let mut widest = 0;
    let mut after = vec![0; lines.len()];
    for (i, line) in lines.iter().enumerate().rev() {
        after[i] = widest;
        if let Some(end) = closer(line).filter(|v| v.starts_with('`')) {
            widest = widest.max(end.len());
        }
    }
    let mut regions = Vec::new();
    let mut offset = 0;
    let mut indented = None;
    let mut fence: Option<(usize, &str)> = None;
    let mut layout = Vec::new();
    let mut previous = "";
    let mut paragraph = false;
    let mut list = false;
    for (line, width) in lines.into_iter().zip(after) {
        let start = offset;
        let end = start + line.len();
        offset = end + 1;
        if let Some((from, token)) = fence {
            if let Some(rest) = continuation(line, &layout) {
                if re!(r"^ {0,3}(`{3,}|~{3,})[ \t]*$")
                    .captures(rest)
                    .is_some_and(|m| m[1].starts_with(token))
                {
                    regions.push(from..end);
                    fence = None;
                    paragraph = true;
                }
                continue;
            }
            regions.push(from..start - 1);
            fence = None;
        }
        let blank = strip(line).is_empty();
        let deep = re!(r"^(?: {4}| {0,3}\t)").is_match(line);
        if !deep
            && !blank
            && let Some(from) = indented.take()
        {
            regions.push(from..start - 1);
        }
        if indented.is_none()
            && let Some((at, run)) = opening(line, width)
        {
            layout = containers(&line[..at], previous);
            previous = "";
            fence = Some((start + at, run));
            continue;
        }
        if !blank && indented.is_none() {
            if deep && !paragraph && !list {
                indented = Some(start);
            } else {
                list = list && line.starts_with([' ', '\t'])
                    || re!(r"^[ \t]*(?:[-+*]|\d+[.)])[ \t]").is_match(line);
            }
        }
        if !blank || re!(r"^[ \t]*(?:[-+*]|\d{1,9}[.)])[ \t]*$").is_match(previous) {
            previous = line;
        }
        paragraph = !blank;
    }
    if let Some(start) = indented.or_else(|| fence.map(|(from, _)| from)) {
        regions.push(start..text.len());
    }
    regions
}

fn inline(text: &str, base: usize, html: bool, regions: &mut Vec<Range<usize>>) {
    let mut candidates = Vec::new();
    let mut ends = HashMap::new();
    let mut blank = text.len();
    let mut pre = None;
    let mut code = None;
    let tokens: Vec<_> = re!(r"(?i)`+|</?(?:pre|code)\b[^<>\n]*>|\n[ \t]*\n")
        .find_iter(text)
        .collect();
    for token in tokens.into_iter().rev() {
        let value = token.as_str();
        if value.starts_with('\n') {
            blank = token.start();
            continue;
        }
        if !html && value.starts_with('<') {
            continue;
        }
        let end = if value.starts_with('`') {
            ends.insert(token.len(), token.end())
                .filter(|&end| end <= blank)
        } else {
            let matching = if value
                .as_bytes()
                .get(1 + usize::from(value.starts_with("</")))
                .is_some_and(|c| c.eq_ignore_ascii_case(&b'p'))
            {
                &mut pre
            } else {
                &mut code
            };
            if value.starts_with("</") {
                *matching = Some(token.end());
                continue;
            }
            *matching
        };
        if let Some(end) = end {
            candidates.push(base + token.start()..base + end);
        }
    }
    let mut next = base;
    for span in candidates.into_iter().rev() {
        if span.start >= next {
            next = span.end;
            regions.push(span);
        }
    }
}

/// Keep literals verbatim. The transformer also receives the byte offset of
/// its prose region so that mid-line text cannot start a heading.
pub(super) fn map(text: &str, rewrite: impl Fn(&str, usize) -> String) -> String {
    transform(text, true, rewrite)
}

pub(super) fn prose(text: &str) -> String {
    transform(text, false, |part, _| part.to_owned())
}

fn transform(text: &str, keep_code: bool, rewrite: impl Fn(&str, usize) -> String) -> String {
    if !text.contains(['`', '<', '\n', '~']) && !text.starts_with(char::is_whitespace) {
        return rewrite(text, 0);
    }
    let regions = spans(text, keep_code);
    let mut pos = 0;
    let mut out = String::with_capacity(text.len());
    for span in regions {
        out.push_str(&rewrite(&text[pos..span.start], pos));
        pos = span.end;
        if keep_code {
            out.push_str(&text[span]);
        }
    }
    out.push_str(&rewrite(&text[pos..], pos));
    out
}

pub(super) fn spans(text: &str, keep_code: bool) -> Vec<Range<usize>> {
    let mut regions = Vec::new();
    let mut pos = 0;
    for block in blocks(text) {
        inline(&text[pos..block.start], pos, keep_code, &mut regions);
        pos = block.end;
        regions.push(block);
    }
    inline(&text[pos..], pos, keep_code, &mut regions);
    regions
}
