//! The parts of a Markdown text that are code. It is all of `rich_code_regions.py` of Hermes.
//!
//! A person sees the text in code as it is, so everything that changes a text leaves code alone. The search goes
//! over the text one time only: each run of backticks looks up its end in a list. All places are bytes.

use std::{collections::HashMap, ops::Range};

use crate::gateway::{
    pattern::{Pattern, group, place},
    python::strip,
    rules::{Rule, live::Live, macros::flow},
};

/// Signs of a quote or of a list that can be before a fence.
macro_rules! block_prefix {
    () => {
        r"[ \t]*(?:(?:>[ \t]*|[-+*][ \t]+|\d+[.)][ \t]+))*"
    };
}

static FENCE_START: Pattern = Pattern::new(
    concat!(block_prefix!(), r"(?P<fence>`{3,}(?![^`\n]*`)|~{3,})"),
    "",
);
/// Models also begin a block after some words, such as "Here is the code: ```bash".
static LATE_FENCE_START: Pattern =
    Pattern::new(r"(?:(?!```)[^\n])*(?P<fence>`{3,})[^`\s]*[ \t]*\r?$", "");
static FENCE_END: Pattern = Pattern::new(
    concat!(block_prefix!(), r"(?P<fence>`{3,}|~{3,})[ \t]*\r?$"),
    "",
);
static LIST_ITEM: Pattern = Pattern::new(r"[ \t]*(?:[-+*]|\d+[.)])[ \t]", "");
static INDENTED: Pattern = Pattern::new(r"(?: {4}| {0,3}\t)", "");
static HTML_START: Pattern = Pattern::new(r"<(pre|code)\b[^<>\n]*>", "i");
static HTML_END: Pattern = Pattern::new(r"</(pre|code)[ \t]*>", "i");

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.rich_code_regions:map_outside_code",
        |call, text: String, html: bool| async {
            let change = Live::argument(call, "transform");
            let (mut result, mut done) = (String::new(), 0);
            for code in regions(&text, html) {
                result += &change.call::<String>("", [&text[done..code.start]]).await?;
                result += &text[code.clone()];
                done = code.end;
            }
            Ok(result + &change.call::<String>("", [&text[done..]]).await?)
        }
    ),
    Rule::plain(
        "plugins.platforms.telegram.rich_code_regions:strip_code",
        &[],
        |call| {
            let text: String = call.get("text")?;
            let (mut result, mut done) = (String::new(), 0);
            for code in regions(&text, false) {
                result += &text[done..code.start];
                done = code.end;
            }
            Some((result + &text[done..]).into())
        },
    ),
];

/// A run of the same letter, such as the backticks around code.
pub(super) fn runs(text: &str, letter: u8) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (place, _) in text.bytes().enumerate().filter(|(_, byte)| *byte == letter) {
        match found.last_mut() {
            Some(run) if run.end == place => run.end += 1,
            _ => found.push(place..place + 1),
        }
    }
    found
}

/// The places of the lines, without their line breaks.
fn lines(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let ends = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
    let ends = ends.map(|(end, _)| end).chain([text.len()]);
    ends.map(|end| {
        let line = start..end;
        start = end + 1;
        line
    })
    .collect()
}

/// The fence that ends a block on this line.
fn end_fence(line: &str) -> Option<&str> {
    group(&FENCE_END.fits_at(line, 0)?, 1)
}

/// For each line, the longest fence of backticks on a later line that can end a block.
fn longest_ends(text: &str, lines: &[Range<usize>]) -> Vec<usize> {
    let (mut longest, mut result) = (0, vec![0; lines.len()]);
    for (index, line) in lines.iter().enumerate().rev() {
        result[index] = longest;
        if let Some(fence) = end_fence(&text[line.clone()]).filter(|fence| fence.starts_with('`')) {
            longest = longest.max(fence.len());
        }
    }
    result
}

/// Blocks with fences and blocks that are indented. A block without an end goes to the end of the text, as in a text
/// that is still growing.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let lines = lines(text);
    let mut found = Vec::new();
    // The letter, the length and the place of the open fence.
    let mut fence: Option<(u8, usize, usize)> = None;
    let mut indented: Option<usize> = None;
    let (mut after_blank, mut in_list) = (true, false);
    let mut ends: Option<Vec<usize>> = None;
    for (index, place) in lines.iter().enumerate() {
        let line = &text[place.clone()];
        if let Some((letter, width, start)) = fence {
            let is_end = |end: &str| end.as_bytes()[0] == letter && end.len() >= width;
            if end_fence(line).is_some_and(is_end) {
                found.push(start..place.end);
                (fence, after_blank) = (None, false);
            }
            continue;
        }
        let is_blank = strip(line).is_empty();
        let is_indented = INDENTED.fits_at(line, 0).is_some();
        if let Some(start) = indented.filter(|_| !is_blank && !is_indented) {
            found.push(start..place.start - 1);
            indented = None;
        }
        let opened = |pattern: &Pattern| Some(pattern.fits_at(line, 0)?.name("fence")?.range());
        let opened = opened(&FENCE_START).or_else(|| {
            let late = opened(&LATE_FENCE_START)?;
            let ends = ends.get_or_insert_with(|| longest_ends(text, &lines));
            (ends[index] >= late.len()).then_some(late)
        });
        if indented.is_none() {
            if let Some(opened) = opened {
                let letter = line.as_bytes()[opened.start];
                fence = Some((letter, opened.len(), place.start + opened.start));
                continue;
            }
            // An indented line cannot end a paragraph or an item of a list.
            if !is_blank && after_blank && !in_list && is_indented {
                indented = Some(place.start);
            } else if !is_blank {
                in_list = LIST_ITEM.fits_at(line, 0).is_some()
                    || (in_list && line.starts_with([' ', '\t']));
            }
        }
        after_blank = is_blank;
    }
    if let Some(start) = fence.map(|(_, _, start)| start).or(indented) {
        found.push(start..text.len());
    }
    found
}

/// Code between backticks, and the elements `<pre>` and `<code>`, in one part of the text.
///
/// A run of backticks ends at the next run with the same length in the same paragraph. A run without an end is text.
fn spans(text: &str, part: Range<usize>, has_html: bool) -> Vec<Range<usize>> {
    let (text, first) = (&text[..part.end], part.start);
    let moved = |run: Range<usize>| run.start + first..run.end + first;
    let ticks: Vec<_> = runs(&text[first..], b'`').into_iter().map(moved).collect();
    let mut by_width: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, run) in ticks.iter().enumerate() {
        by_width.entry(run.len()).or_default().push(index);
    }
    let blanks = blank_lines(text, first);
    let names = |pattern: &'static Pattern| {
        pattern.all(&text[first..]).map(move |found| {
            let name = group(&found, 1).unwrap_or_default().to_ascii_lowercase();
            (moved(place(&found)), name)
        })
    };
    let starts: Vec<_> = if has_html {
        names(&HTML_START).collect()
    } else {
        Vec::new()
    };
    let mut ends: HashMap<String, Vec<usize>> = HashMap::new();
    if !starts.is_empty() {
        for (place, name) in names(&HTML_END) {
            ends.entry(name).or_default().push(place.start);
        }
    }
    let mut found = Vec::new();
    let (mut done, mut tick, mut starts) = (first, 0, starts.into_iter().peekable());
    loop {
        let run = ticks.get(tick);
        if let Some((start, name)) =
            starts.next_if(|(start, _)| run.is_none_or(|run| start.start < run.start))
        {
            let ends = ends.get(&name).map_or(&[][..], Vec::as_slice);
            let end = ends.get(ends.partition_point(|end| *end < start.end));
            if let Some(end) = end.filter(|_| start.start >= done) {
                let end = end + text[*end..].find('>').map_or(0, |length| length + 1);
                found.push(start.start..end);
                done = end;
            }
            continue;
        }
        let Some(run) = run else {
            return found;
        };
        tick += 1;
        if run.start < done {
            continue;
        }
        let same = by_width.get(&run.len()).map_or(&[][..], Vec::as_slice);
        let Some(end) = same.get(same.partition_point(|index| *index < tick)) else {
            continue;
        };
        let blank = blanks.get(blanks.partition_point(|blank| *blank < run.end));
        if blank.is_some_and(|blank| *blank < ticks[*end].start) {
            continue;
        }
        done = ticks[*end].end;
        found.push(run.start..done);
        tick = end + 1;
    }
}

/// The line breaks before an empty line.
fn blank_lines(text: &str, first: usize) -> Vec<usize> {
    let bytes = text.as_bytes();
    let is_before_blank = |place: &usize| {
        let mut rest = bytes[place + 1..].iter();
        bytes[*place] == b'\n' && rest.find(|byte| !matches!(byte, b' ' | b'\t')) == Some(&b'\n')
    };
    (first..text.len()).filter(is_before_blank).collect()
}

/// The places of all code, from the first to the last. `has_html` counts `<pre>` and `<code>` too.
pub(super) fn regions(text: &str, has_html: bool) -> Vec<Range<usize>> {
    let (mut found, mut done) = (Vec::new(), 0);
    let end = text.len()..text.len();
    for block in blocks(text).into_iter().chain([end]) {
        found.extend(spans(text, done..block.start, has_html));
        done = block.end;
        if !block.is_empty() {
            found.push(block);
        }
    }
    found
}

/// The text, with a change in each part that is no code.
pub(super) fn outside(text: &str, change: impl Fn(&str) -> String) -> String {
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for code in regions(text, true) {
        result += &change(&text[done..code.start]);
        result += &text[code.clone()];
        done = code.end;
    }
    result + &change(&text[done..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> Vec<&str> {
        let places = regions(text, true).into_iter();
        places.map(|place| &text[place]).collect()
    }

    /// The results come from Hermes.
    #[test]
    fn code_ends_where_hermes_ends_it() {
        assert_eq!(code("a `b` ``c`d`` `e"), ["`b`", "``c`d``"]);
        assert_eq!(code("> ```py\n> x\n> ```\nend"), ["```py\n> x\n> ```"]);
        assert_eq!(code("so: ```bash\nls\n```\n$5"), ["```bash\nls\n```"]);
        assert_eq!(code("Use ``` to open. $5"), [""; 0]);
        assert_eq!(code("a\n\n    x\n    y\nb"), ["    x\n    y"]);
        assert_eq!(code("<PRE>a</pre> <code>b"), ["<PRE>a</pre>"]);
        assert_eq!(code("a `b\n\nc` d"), [""; 0]);
    }
}
