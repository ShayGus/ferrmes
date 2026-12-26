//! A run of asterisks may end one style and start another. Pair the
//! delimiters before emitting anything, so unpaired characters remain visible.

use std::ops::Range;

use super::{Fragments, QUOTE, escape, is_whitespace};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Bold,
    Italic,
}

impl Style {
    const fn mark(self) -> char {
        match self {
            Self::Italic => '_',
            Self::Bold => '*',
        }
    }
}

struct Stars {
    span: Range<usize>,
    may_open: bool,
    may_close: bool,
    left: usize,
    opens: Vec<Style>,
    closes: Vec<Style>,
}

fn escaped(text: &str, at: usize) -> bool {
    text.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|b| **b == b'\\')
        .count()
        % 2
        == 1
}

impl Stars {
    fn new(text: &str, mut span: Range<usize>) -> Option<Self> {
        span.start += usize::from(escaped(text, span.start));
        (!span.is_empty()).then(|| Self {
            may_open: text[span.end..]
                .chars()
                .next()
                .is_some_and(|ch| !is_whitespace(ch)),
            may_close: text[..span.start]
                .chars()
                .next_back()
                .is_some_and(|ch| !is_whitespace(ch)),
            left: span.len(),
            span,
            opens: Vec::new(),
            closes: Vec::new(),
        })
    }

    /// The CommonMark rule of three keeps the star of a multiplication
    /// inside a bold span, for instance.
    fn accepts(&self, closer: &Self) -> bool {
        let (a, b) = (self.span.len(), closer.span.len());
        !(self.may_close || closer.may_open) || !(a + b).is_multiple_of(3) || a.is_multiple_of(3)
    }

    fn can_cross(&self, closer: &Self, edges: &Edges) -> bool {
        let start = self.span.end;
        if self.left >= 2 && closer.left >= 2 {
            !contains(&edges.paragraphs, start, closer.span.start)
        } else {
            !contains(&edges.lines, start, closer.span.start)
        }
    }
}

fn contains(points: &[usize], start: usize, end: usize) -> bool {
    points
        .get(points.partition_point(|pos| *pos < start))
        .is_some_and(|pos| *pos < end)
}

/// A paragraph ends at a blank line or either edge of a quote line.
/// Index boundaries once, including when one opener has many possible closers.
struct Edges {
    lines: Vec<usize>,
    paragraphs: Vec<usize>,
}

impl Edges {
    fn new(text: &str) -> Self {
        let quoted = |line: &str| line.starts_with('>') || line.starts_with(QUOTE);
        let mut start = 0;
        let mut edges = Self {
            lines: vec![],
            paragraphs: vec![],
        };
        for (i, _) in text.match_indices('\n') {
            edges.lines.push(i);
            let after = &text[i + 1..];
            if after.starts_with('\n') || quoted(&text[start..]) || quoted(after) {
                edges.paragraphs.push(i);
            }
            start = i + 1;
        }
        edges
    }
}

#[derive(Default)]
struct Open {
    /// Index of the candidate and nearest candidate with two stars left.
    possible: Vec<(usize, Option<usize>)>,
    /// An incompatible opener need not be rechecked by the same closer.
    floor: [usize; 6],
}

impl Open {
    fn push(&mut self, i: usize, left: usize) {
        let double = if left >= 2 {
            Some(self.possible.len())
        } else {
            self.possible.last().and_then(|x| x.1)
        };
        self.possible.push((i, double));
    }

    fn nearest(&mut self, runs: &[Stars], close: &Stars, edges: &Edges) -> Option<usize> {
        let floor = &mut self.floor[close.span.len() % 3 + 3 * usize::from(close.may_open)];
        for (depth, &(i, double)) in self.possible.iter().enumerate().rev() {
            if i < *floor {
                break;
            }
            let candidate = &runs[i];
            if !candidate.accepts(close) {
                continue;
            }
            // A plain double closer prefers an earlier double opener over
            // one single star in a glob such as **rm *.tmp**.
            if close.span.len() == 2
                && close.left == 2
                && candidate.left == 1
                && let Some(at) = double
                && let earlier = &runs[self.possible[at].0]
                && earlier.accepts(close)
                && earlier.can_cross(close, edges)
            {
                return Some(at);
            }
            return candidate.can_cross(close, edges).then_some(depth);
        }
        if let Some((index, _)) = self.possible.last() {
            *floor = *index + 1;
        }
        None
    }

    fn pair(&mut self, runs: &mut [Stars], close: &mut Stars, edges: &Edges) {
        while close.left > 0 && close.may_close {
            let Some(depth) = self.nearest(runs, close, edges) else {
                break;
            };
            let index = self.possible[depth].0;
            let opener = &mut runs[index];
            self.possible.truncate(depth);
            let (kind, used) = if opener.left >= 2 && close.left >= 2 {
                (Style::Bold, 2)
            } else {
                (Style::Italic, 1)
            };
            opener.left -= used;
            close.left -= used;
            opener.opens.push(kind);
            close.closes.push(kind);
            if opener.left > 0 {
                self.push(index, opener.left);
            }
        }
        if close.left > 0 && close.may_open {
            self.push(runs.len(), close.left);
        }
    }
}

#[derive(Default)]
struct Styled {
    depth: [usize; 2],
    plain: String,
    current: String,
}

impl Styled {
    fn text(&mut self, text: &str) {
        if self.depth == [0, 0] {
            self.plain.push_str(text);
        } else {
            self.current.push_str(&escape(text));
        }
    }
    fn markers(&mut self, mut run: Stars, fields: &mut Fragments) {
        run.opens.reverse();
        // Adjacent identical styles continue, otherwise the double mark
        // could turn into underline or an empty entity.
        if let Some(&style) = run.closes.last()
            && run.opens.first() == Some(&style)
            && run.closes.iter().filter(|s| **s == style).count() == self.depth[style as usize]
            && let Some(i) = run.closes.iter().position(|s| *s == style)
        {
            run.closes.remove(i);
            run.opens.remove(0);
        }
        for style in run.closes {
            let depth = &mut self.depth[style as usize];
            *depth -= 1;
            if *depth == 0 {
                self.current.push(style.mark());
            }
        }
        if self.depth == [0, 0] && !self.current.is_empty() {
            self.plain.push_str(&fields.keep(&self.current));
            self.current.clear();
        }
        if run.left > 0 {
            self.text(&"*".repeat(run.left));
        }
        for style in run.opens {
            let depth = &mut self.depth[style as usize];
            if *depth == 0 {
                self.current.push(style.mark());
            }
            *depth += 1;
        }
    }
}

pub(super) fn render(text: &str, fields: &mut Fragments) -> String {
    if !text.contains('*') {
        return text.to_owned();
    }
    let mut runs = Vec::new();
    let mut stack = Open::default();
    let edges = Edges::new(text);
    for mut run in re!(r"\*+")
        .find_iter(text)
        .filter_map(|hit| Stars::new(text, hit.range()))
    {
        stack.pair(&mut runs, &mut run, &edges);
        runs.push(run);
    }
    let mut out = Styled::default();
    let mut pos = 0;
    for run in runs {
        out.text(&text[pos..run.span.start]);
        pos = run.span.end;
        out.markers(run, fields);
    }
    out.text(&text[pos..]);
    out.plain
}

/// An asterisk, strike or spoiler mark in an address is literal unless
/// prose before the address opened an entity which would otherwise stay open.
#[derive(Clone, Copy)]
struct Pending<'a> {
    mark: &'a str,
    fallback: Option<(usize, usize)>,
}

fn release(stack: &mut Vec<Pending<'_>>, keep: usize, ends: &mut [usize]) {
    for open in stack.drain(keep..) {
        if let Some((i, end)) = open.fallback {
            ends[i] = end;
        }
    }
}

fn prose<'a>(text: &'a str, span: Range<usize>, stack: &mut Vec<Pending<'a>>, ends: &mut [usize]) {
    for hit in re!(r"\*+|~~|\|\||\n+").find_iter(&text[span.clone()]) {
        let i = hit.start() + span.start;
        let end = hit.end() + span.start;
        let mut mark = hit.as_str();
        if mark.starts_with('\n') {
            if mark.len() > 1 {
                release(stack, 0, ends);
            } else {
                stack.retain(|p| {
                    if p.mark == "**" {
                        return true;
                    }
                    if let Some((index, to)) = p.fallback {
                        ends[index] = to;
                    }
                    false
                });
            }
            continue;
        }
        if escaped(text, i) {
            if !mark.starts_with('*') || mark.len() == 1 {
                continue;
            }
            mark = &mark[1..];
        }
        let stars = mark.starts_with('*');
        if !stars
            || text[..i]
                .chars()
                .next_back()
                .is_some_and(|x| !is_whitespace(x))
        {
            while !mark.is_empty() {
                let Some(at) = stack.iter().rposition(|p| {
                    p.mark == mark
                        || stars
                            && p.mark.starts_with('*')
                            && !(p.mark.len() + mark.len()).is_multiple_of(3)
                }) else {
                    break;
                };
                release(stack, at + 1, ends);
                let old = stack[at].mark;
                let used = old.len().min(mark.len());
                if used == old.len() {
                    stack.pop();
                } else {
                    stack[at].mark = &old[used..];
                }
                mark = &mark[used..];
            }
        }
        if !mark.is_empty()
            && (!stars
                || text[end..]
                    .chars()
                    .next()
                    .is_some_and(|x| !is_whitespace(x)))
        {
            stack.push(Pending {
                mark,
                fallback: None,
            });
        }
    }
}

fn address_end(url: &str) -> usize {
    let mut extra = url
        .matches(')')
        .count()
        .saturating_sub(url.matches('(').count());
    url.trim_end_matches(|c: char| {
        if extra > 0 && c == ')' {
            extra -= 1;
            true
        } else {
            ".,;:!?'\"".contains(c)
        }
    })
    .len()
}

fn fallback(url: &str, index: usize, start: usize, stack: &mut [Pending<'_>]) {
    for hit in re!(r"[*~|]+").find_iter(url) {
        if url[hit.end()..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii() && !".,;:!?'\")]}".contains(ch))
        {
            continue;
        }
        let at = hit.start() + usize::from(escaped(url, hit.start()));
        let mut marks = &url[at..hit.end()];
        let mut closers = Vec::new();
        for (n, opener) in stack.iter().enumerate().rev().take(8) {
            if marks.is_empty() {
                break;
            }
            if opener.fallback.is_some() {
                continue;
            }
            if let Some(rest) = marks.strip_prefix(opener.mark) {
                closers.push(n);
                marks = rest;
            } else if marks.starts_with('*')
                && opener.mark.starts_with('*')
                && !((opener.mark.len() + marks.len()).is_multiple_of(3) && opener.mark.len() != 3)
            {
                closers.push(n);
                marks = "";
            }
        }
        if !closers.is_empty() && marks.is_empty() {
            let end = start + address_end(&url[..at]);
            for n in closers {
                stack[n].fallback = Some((index, end));
            }
            return;
        }
    }
}

pub(super) fn urls(text: &str, fields: &mut Fragments) -> String {
    if !text.contains("://") {
        return text.to_owned();
    }
    // Python's word boundary includes all Unicode numbers, but excludes
    // standalone combining marks. Regex's `\b` has different semantics.
    let matches: Vec<_> =
        re!(r"(?i)(?:^|[^\p{L}\p{N}_])([a-z][a-z0-9+.-]*://[^\s<>\x00\x1c-\x1f]+)")
            .captures_iter(text)
            .filter_map(|group| group.get(1))
            .collect();
    let mut ends = Vec::new();
    let mut stack = Vec::new();
    let mut at = 0;
    for (i, hit) in matches.iter().enumerate() {
        prose(text, at..hit.start(), &mut stack, &mut ends);
        ends.push(hit.start() + address_end(hit.as_str()));
        fallback(hit.as_str(), i, hit.start(), &mut stack);
        at = hit.end();
    }
    prose(text, at..text.len(), &mut stack, &mut ends);
    release(&mut stack, 0, &mut ends);
    let mut out = String::new();
    at = 0;
    for (hit, end) in matches.into_iter().zip(ends) {
        out.push_str(&text[at..hit.start()]);
        out.push_str(&fields.keep(&escape(&text[hit.start()..end])));
        at = end;
    }
    out.push_str(&text[at..]);
    out
}
