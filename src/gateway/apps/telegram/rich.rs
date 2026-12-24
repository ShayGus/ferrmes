//! Markdown for a rich message of Telegram. It is all of `rich_markdown.py` of Hermes.
//!
//! Telegram reads more as a heading than Markdown does, and it joins lines that a person wrote one below the other.
//! These functions change such places, and they leave code and formulas alone. All places are bytes.

use std::{borrow::Cow, collections::HashMap, ops::Range};

use crate::gateway::{
    pattern::{Pattern, place},
    python::{is_space, strip},
    rules::{Rule, macros::plain},
};

macro_rules! block_prefix {
    () => {
        r"[ \t]*(?:(?:>[ \t]*|[-+*][ \t]+|\d+[.)][ \t]+))*"
    };
}
macro_rules! fence_open {
    () => {
        r"(?P<fence>`{3,}(?=[^`\n]*$)|~{3,})"
    };
}
macro_rules! literal {
    () => {
        concat!(
            r"^(?P<fence_prefix>",
            block_prefix!(),
            ")",
            fence_open!(),
            r"[^\n]*|(?P<tick>`)|(?P<math>\$\$)"
        )
    };
}

static LITERAL: Pattern = Pattern::new(literal!(), "ms");
static LITERAL_OR_HASH: Pattern = Pattern::new(
    concat!(
        literal!(),
        "|(?P<prefix>^",
        block_prefix!(),
        r")(?P<hashes>#+)(?=[^\s#])"
    ),
    "ms",
);
/// The ends of a line that a formula cannot cross: an empty line or the start of a fence.
static FORMULA_BREAK: Pattern = Pattern::new(
    r"\n(?=[ \t]*(?:>[ \t]*)*(?:\n|$)| {0,3}(?:(?:>[ \t]*|[-+*][ \t]+|\d+[.)][ \t]+))*~{3,})",
    "m",
);
/// The ends of a line that code in a line cannot cross, because the paragraph ends there.
static PARAGRAPH_BREAK: Pattern = Pattern::new(
    concat!(
        r"\n(?=[ \t]*\n| {0,3}#{1,6}(?:[ \t]|$)| {0,3}(?:>[ \t]*)*(?:[-+*]|1[.)])[ \t]+\S",
        r"| {0,3}(?:(?:>[ \t]*|[-+*][ \t]+|1[.)][ \t]+))*(?:`{3,}[^`\n]*$|~{3,}))",
        r"|(?<=\n) {0,3}#{1,6}(?:[ \t][^\n]*)?(?=\n)|\A {0,3}#{1,6}(?:[ \t][^\n]*)?(?=\n)",
    ),
    "m",
);
static MARKER: Pattern = Pattern::new(r"[ \t]*(?:(?P<quote>>)[ \t]?|(?:[-+*]|\d+[.)])[ \t]+)", "");
static QUOTE_MARKER: Pattern = Pattern::new(r" {0,3}> ?", "");
static LIST_ITEM: Pattern = Pattern::new(r" *(?:[-+*]|\d{1,9}[.)])(?:[ \t]+(?=\S)|[ \t]*$)", "");
static FENCE_CLOSE: Pattern = Pattern::new(r"( *)(`{3,}|~{3,})[ \t]*", "");
static FENCE_OPEN_LINE: Pattern = Pattern::new(concat!(r"[ \t]*", fence_open!()), "");
/// Blocks of code and tables. Telegram shows their lines as they are.
static KEPT: Pattern = Pattern::new(
    concat!(
        r"(?:```[^\n]*\n[\s\S]*?```)|(?:^[^\n]*\|[^\n]*\n",
        r"[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)+\|?[ \t]*(?:\n[^\n]*\|[^\n]*)*)",
    ),
    "m",
);
/// In Markdown only a list that begins at 1 can end a paragraph.
static LATE_ORDERED_ITEM: Pattern = Pattern::new(r" {0,3}(?!1[.)])\d{1,9}[.)][ \t]+\S", "");
static CONTAINER_LINE: Pattern = Pattern::new(r" {0,3}(?:>|[-+*][ \t]|\d{1,9}[.)][ \t])", "");
static RULER: Pattern = Pattern::new(r"(?:[-*_][ \t]*){3,}", "");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.rich_markdown:fence_opener",
        &[],
        |call, line: String| fence_of(&line)
    ),
    plain!(
        "plugins.platforms.telegram.rich_markdown:closes_fence",
        &[],
        |call, line: String, fence: String| closes_fence(&line, &fence)
    ),
    plain!(
        "plugins.platforms.telegram.rich_markdown:escape_literal_hash_prefixes",
        &[],
        |call, text: String| with_plain_hashes(&text)
    ),
    plain!(
        "plugins.platforms.telegram.rich_markdown:_rich_separate_ordered_lists",
        &[],
        |call, text: String| with_own_lists(&text)
    ),
    plain!(
        "plugins.platforms.telegram.rich_markdown:rich_normalize_linebreaks",
        &[],
        |call, text: String| with_line_breaks(&text)
    ),
];

/// The backticks or `~` that begin a block of code in this line.
pub(super) fn fence_of(line: &str) -> Option<&str> {
    let start = FENCE_OPEN_LINE.fits_at(line, 0)?.name("fence")?.range();
    Some(&line[start])
}

pub(super) fn closes_fence(line: &str, fence: &str) -> bool {
    closes(
        &expanded(line.trim_start_matches([' ', '\t'])),
        fence,
        usize::MAX,
    )
}

fn closes(line: &str, fence: &str, most_indent: usize) -> bool {
    FENCE_CLOSE.fits(line).is_some_and(|close| {
        let size = |number| close.get(number).map_or(0, |group| group.range().len());
        close
            .get(2)
            .is_some_and(|end| end.as_str().as_bytes()[0] == fence.as_bytes()[0])
            && size(2) >= fence.len()
            && size(1) <= most_indent
    })
}

/// `text.expandtabs(4)`.
fn expanded(text: &str) -> Cow<'_, str> {
    if !text.contains('\t') {
        return Cow::Borrowed(text);
    }
    let (mut result, mut column) = (String::with_capacity(text.len() + 8), 0);
    for letter in text.chars() {
        match letter {
            '\t' => {
                let spaces = 4 - column % 4;
                result.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            _ => {
                result.push(letter);
                column = if matches!(letter, '\n' | '\r') {
                    0
                } else {
                    column + 1
                };
            }
        }
    }
    Cow::Owned(result)
}

fn columns(text: &str) -> usize {
    expanded(text).chars().count()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A quote or an item of a list around a block of code.
#[derive(Clone, Copy)]
enum Container {
    /// Each line of a quote repeats its sign.
    Quote,
    /// The lines of an item begin at this column.
    Item(usize),
}

/// The places around a fence, and the largest indent of its end.
struct Layout {
    containers: Vec<Container>,
    most_indent: usize,
}

fn layout(text: &str, start: usize, prefix: &str) -> Option<Layout> {
    let normal = |containers, indent: usize| {
        (indent < 4).then_some(Layout {
            containers,
            most_indent: 3,
        })
    };
    let (mut containers, mut done) = (Vec::new(), 0);
    while let Some(marker) = MARKER.fits_at(prefix, done) {
        let place = place(&marker);
        containers.push(if marker.name("quote").is_some() {
            Container::Quote
        } else {
            Container::Item(columns(&prefix[place.clone()]))
        });
        done = place.end;
    }
    let own_indent = columns(&prefix[done..]);
    if !containers.is_empty() || own_indent == 0 {
        return normal(containers, own_indent);
    }
    // The fence can be in the item of the line above it.
    let line = line_before(text, start);
    let above = &text[..start.saturating_sub(1)];
    let above = &above[above.rfind('\n').map_or(0, |end| end + 1)..];
    let width = line.as_ref().and_then(|line| {
        let item = place(&LIST_ITEM.fits_at(line, 0)?);
        if item.end < line.len() {
            Some(line[item].chars().count())
        } else if strip(above).is_empty() {
            None // an empty item and an empty line: the item has ended
        } else {
            Some(line[item].trim_end_matches(is_space).chars().count() + 1)
        }
    });
    match width {
        Some(width) if width <= own_indent => {
            normal(vec![Container::Item(width)], own_indent - width)
        }
        _ if own_indent >= 4 && line.is_some_and(|line| indent(&line) >= 2) => Some(Layout {
            containers,
            most_indent: own_indent,
        }),
        _ => normal(containers, own_indent),
    }
}

/// The last line with text before this place.
fn line_before(text: &str, start: usize) -> Option<Cow<'_, str>> {
    let mut end = start.checked_sub(1)?;
    while end > 0 {
        let start = text[..end].rfind('\n').map_or(0, |place| place + 1);
        if !strip(&text[start..end]).is_empty() {
            return Some(expanded(&text[start..end]));
        }
        end = start.checked_sub(1)?;
    }
    None
}

/// The end of a block of code: its last line, the end of the quote or item around it, or the end of the text.
fn fence_end(text: &str, first_line_end: usize, fence: &str, layout: &Layout) -> usize {
    let mut line_end = first_line_end;
    while line_end < text.len() {
        let start = line_end + 1;
        line_end = text[start..]
            .find('\n')
            .map_or(text.len(), |end| start + end);
        let mut rest = Cow::Borrowed(&text[start..line_end]);
        for container in &layout.containers {
            match container {
                Container::Quote => {
                    let Some(quote) = QUOTE_MARKER.fits_at(&rest, 0) else {
                        return start - 1;
                    };
                    let end = place(&quote).end;
                    rest = Cow::Owned(rest[end..].to_owned());
                }
                Container::Item(_) if strip(&rest).is_empty() => {}
                Container::Item(width) => {
                    let line = expanded(&rest);
                    if indent(&line) < *width {
                        return start - 1;
                    }
                    rest = Cow::Owned(line[*width..].to_owned());
                }
            }
        }
        if closes(&expanded(&rest), fence, layout.most_indent) {
            return line_end;
        }
    }
    text.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Fence,
    Formula,
    Code,
    /// `#` at the start of a block with no space after it. The number is the size of the signs before it.
    Hashes(usize),
}

/// The code, the formulas and (when the pattern has them) the hashes of a text, in their order.
fn literals(pattern: &Pattern, text: &str) -> Vec<(Range<usize>, Kind)> {
    let ticks = super::code::runs(text, b'`');
    let mut starts_by_size: HashMap<usize, Vec<usize>> = HashMap::new();
    for run in &ticks {
        starts_by_size.entry(run.len()).or_default().push(run.start);
    }
    let breaks: Vec<usize> = PARAGRAPH_BREAK
        .all(text)
        .map(|found| place(&found).end)
        .collect();
    let formulas: Vec<usize> = text.match_indices("$$").map(|(place, _)| place).collect();
    let formula_breaks: Vec<usize> = FORMULA_BREAK
        .all(text)
        .map(|found| place(&found).start)
        .collect();
    let mut result = Vec::new();
    let mut from = 0;
    while let Some(found) = pattern.first_from(text, from) {
        let whole = place(&found);
        let range = |name| found.name(name).map(|group| group.range());
        if let Some(fence) = range("fence") {
            let prefix = range("fence_prefix").unwrap_or_default();
            let Some(layout) = layout(text, whole.start, &text[prefix]) else {
                from = fence.start; // normal text, and its backticks are code in a line
                continue;
            };
            from = fence_end(text, whole.end, &text[fence], &layout);
            result.push((whole.start..from, Kind::Fence));
        } else if range("math").is_some() {
            from = formula_end(whole.end, &formulas, &formula_breaks, &ticks, text.len());
            if from > whole.end {
                result.push((whole.start..from, Kind::Formula));
            }
        } else if let Some(hashes) = range("hashes") {
            result.push((whole.clone(), Kind::Hashes(hashes.start - whole.start)));
            from = whole.end;
        } else {
            let run = &ticks[ticks.partition_point(|run| run.start <= whole.start) - 1];
            let before = &text[..whole.start];
            let slashes = before.len() - before.trim_end_matches('\\').len();
            let code = whole.start + slashes % 2; // a backtick after a `\` is a letter
            from = run.end;
            let ends = starts_by_size
                .get(&(run.end - code))
                .map_or(&[][..], Vec::as_slice);
            let end = ends.get(ends.partition_point(|start| *start <= run.end));
            let next_break = breaks.get(breaks.partition_point(|place| *place < run.end));
            if let Some(end) = end
                && code < run.end
                && next_break.is_none_or(|next| end < next)
            {
                from = end + run.end - code;
                result.push((code..from, Kind::Code));
            }
        }
    }
    result
}

/// The end of the formula after this `$$`, or the same place when the `$$` is normal text. In a text that is not
/// finished, the formula goes to the end.
fn formula_end(
    after: usize,
    formulas: &[usize],
    breaks: &[usize],
    ticks: &[Range<usize>],
    size: usize,
) -> usize {
    let next = |places: &[usize]| {
        let next = places.get(places.partition_point(|place| *place < after));
        next.copied()
    };
    let tick = ticks.get(ticks.partition_point(|run| run.start < after));
    let limit = next(breaks)
        .unwrap_or(size)
        .min(tick.map_or(size, |run| run.start));
    match next(formulas) {
        Some(end) if end + 2 <= limit => end + 2,
        None if limit == size => size,
        _ => after,
    }
}

/// `#89` and `#tag` at the start of a block stay as text.
pub(super) fn with_plain_hashes(text: &str) -> String {
    if !text.contains('#') {
        return text.to_owned();
    }
    let (mut result, mut done) = (String::with_capacity(text.len() + 8), 0);
    for (place, kind) in literals(&LITERAL_OR_HASH, text) {
        if let Kind::Hashes(prefix) = kind {
            let hashes = place.start + prefix;
            result += &text[done..hashes];
            result += &r"\#".repeat(place.end - hashes);
            done = place.end;
        }
    }
    result + &text[done..]
}

/// An empty line before a list with numbers that follows a paragraph and does not begin at 1.
fn with_own_lists(text: &str) -> String {
    #[derive(PartialEq)]
    enum Block {
        Paragraph,
        Container,
    }
    if !LATE_ORDERED_ITEM.is_in(text) {
        return text.to_owned();
    }
    let mut kept = literals(&LITERAL, text).into_iter().peekable();
    let (mut lines, mut block, mut next) = (Vec::new(), None, 0);
    for line in text.split('\n') {
        let start = next;
        next += line.len() + 1;
        while kept.next_if(|(place, _)| place.end <= start).is_some() {}
        if let Some((_, kind)) = kept.peek().filter(|(place, _)| place.start < start) {
            if *kind == Kind::Fence {
                block = None;
            }
        } else if strip(line).is_empty() {
            block = None;
        } else if block == Some(Block::Paragraph) && LATE_ORDERED_ITEM.fits_at(line, 0).is_some() {
            lines.push("");
            block = Some(Block::Container);
        } else if CONTAINER_LINE.fits_at(line, 0).is_some() {
            block = Some(Block::Container);
        } else if line.starts_with(is_space) {
            // It continues the block.
        } else if RULER.fits(strip(line)).is_some() {
            block = None;
        } else {
            block = block.or(Some(Block::Paragraph));
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// Each single line break as a hard one, so that Telegram keeps the lines apart.
pub(super) fn with_line_breaks(text: &str) -> String {
    if !text.contains('\n') {
        return text.to_owned();
    }
    let normal = |text: &str| {
        let text = with_own_lists(text);
        let bytes = text.as_bytes();
        let (mut result, mut done) = (String::with_capacity(text.len() + 16), 0);
        for (place, _) in text.match_indices('\n') {
            let is_break = |place: Option<usize>| {
                place
                    .and_then(|place| bytes.get(place))
                    .is_some_and(|byte| *byte == b'\n')
            };
            if !is_break(place.checked_sub(1)) && !is_break(Some(place + 1)) {
                result += &text[done..place];
                result += "  ";
                done = place;
            }
        }
        result + &text[done..]
    };
    let (mut result, mut done) = (String::with_capacity(text.len() + 16), 0);
    for kept in KEPT.all(text).map(|found| place(&found)) {
        result += &normal(&text[done..kept.start]);
        result += &text[kept.clone()];
        done = kept.end;
    }
    result + &normal(&text[done..])
}
