//! Finds the place of an edit also when the model did not copy the text exactly (`tools/builtin/files/fuzzy.py`).
//!
//! A chain of ways to search goes from exact to similar. The first one that finds something decides.

pub(crate) mod no_text;

use std::{collections::HashSet, ops::Range, sync::LazyLock};

use regex::Regex;

use crate::{
    difflib::{Opcode, SequenceMatcher, Tag},
    escapes, line_endings,
    python::{
        first_chars, is_blank, is_space, length, lines, next_number, number_of_digits, repr, strip,
        strip_start,
    },
    regex,
};

type Span = Range<usize>;

const IDENTICAL_STRINGS_ERROR: &str = "No edit was applied because old_string and new_string are identical. \
     Provide the existing text to replace in old_string and the changed replacement text in new_string.";
const EMPTY_ERROR: &str = "old_string is empty — nothing to match. Set old_string to the exact existing text the \
     replacement should replace (read the file first if unsure). To create a new file or fully rewrite one, use \
     write_file instead. Do not re-send this call unchanged.";
const BLANK_ERROR: &str = "old_string is only whitespace — provide non-blank text to match. Set it to the exact \
     existing text the replacement should replace (read the file first if unsure). Do not re-send this call unchanged.";
const NO_MATCH_ERROR: &str = "Could not find a match for old_string in the file";
const GUTTER_STRIPPED_NOTE: &str = "old_string carried read_file's line-number prefixes (`N|`); they were stripped \
     before matching. Send file text without the `N|` gutter next time.";
const GUTTER_NEW_STRING_ERROR: &str = "old_string looks like read_file output with its `N|` line-number prefixes, but \
     new_string's `N|` prefixes are not a clean read_file gutter (missing on some non-blank lines, or not numbered \
     consecutively), so the intended replacement text is ambiguous. Resend both strings without any `N|` prefixes.";
const GUTTER_MISS_SUFFIX: &str = " (its read_file `N|` line-number prefixes were stripped first; only an exact or \
     whitespace-tolerant match of the remaining text is accepted)";

/// What the replacement does with the line endings of the file.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Endings<'k> {
    /// Each replacement takes the endings of the lines that it replaces.
    Keep,
    /// As `Keep`, with the line of `old` that each line of `new` keeps. A patch says that for its context lines.
    KeepLines(&'k [Option<usize>]),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub(crate) content: String,
    pub(crate) count: usize,
    pub(crate) strategy: Strategy,
}

/// Why an edit changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotReplaced {
    /// The text for the model.
    Because(String),
    /// The text of an error that Python raises. It ends the whole call.
    Raised(String),
}

impl From<String> for NotReplaced {
    fn from(reason: String) -> Self {
        Self::Because(reason)
    }
}

/// The ways to search, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strategy {
    Exact,
    LineTrimmed,
    WhitespaceNormalized,
    IndentationFlexible,
    EscapeNormalized,
    TrimmedBoundary,
    UnicodeNormalized,
    WhitespaceCollapsed,
    BlockAnchor,
    ContextAware,
}

use Strategy::{
    BlockAnchor, ContextAware, EscapeNormalized, Exact, IndentationFlexible, LineTrimmed,
    TrimmedBoundary, UnicodeNormalized, WhitespaceCollapsed, WhitespaceNormalized,
};

const PRECISE: [Strategy; 8] = [
    Exact,
    LineTrimmed,
    WhitespaceNormalized,
    IndentationFlexible,
    EscapeNormalized,
    TrimmedBoundary,
    UnicodeNormalized,
    WhitespaceCollapsed,
];
const SIMILAR: [Strategy; 2] = [BlockAnchor, ContextAware];

impl Strategy {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Exact => "exact",
            LineTrimmed => "line_trimmed",
            WhitespaceNormalized => "whitespace_normalized",
            IndentationFlexible => "indentation_flexible",
            EscapeNormalized => "escape_normalized",
            TrimmedBoundary => "trimmed_boundary",
            UnicodeNormalized => "unicode_normalized",
            WhitespaceCollapsed => "whitespace_collapsed",
            BlockAnchor => "block_anchor",
            ContextAware => "context_aware",
        }
    }

    fn is_similarity(self) -> bool {
        SIMILAR.contains(&self)
    }

    fn find(self, content: &str, pattern: &str) -> Vec<Span> {
        match self {
            Exact => find_exact(content, pattern),
            LineTrimmed => find_lines(content, pattern, |_, _, line| strip(line)),
            WhitespaceNormalized => find_whitespace_normalized(content, pattern),
            IndentationFlexible => find_lines(content, pattern, |_, _, line| strip_start(line)),
            EscapeNormalized => {
                let unescaped = pattern
                    .replace("\\n", "\n")
                    .replace("\\t", "\t")
                    .replace("\\r", "\r");
                if unescaped == pattern {
                    Vec::new()
                } else {
                    find_exact(content, &unescaped)
                }
            }
            TrimmedBoundary => find_lines(content, pattern, |at, count, line| {
                if at == 0 || at + 1 == count {
                    strip(line)
                } else {
                    line
                }
            }),
            UnicodeNormalized => find_unicode_normalized(content, pattern),
            WhitespaceCollapsed => find_whitespace_collapsed(content, pattern),
            BlockAnchor => find_block_anchor(content, pattern),
            ContextAware => find_context_aware(content, pattern),
        }
    }
}

/// `UNICODE_MAP`: the signs of a text program and the signs of a keyboard for them.
fn ascii_form(ch: char) -> Option<&'static str> {
    Some(match ch {
        '\u{201c}' | '\u{201d}' => "\"",
        '\u{2018}' | '\u{2019}' => "'",
        '\u{2014}' => "--",
        '\u{2013}' | '\u{2212}' => "-",
        '\u{2026}' => "...",
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => " ",
        _ => return None,
    })
}

fn unicode_normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ascii_form(ch) {
            Some(form) => out.push_str(form),
            None => out.push(ch),
        }
    }
    out
}

fn find_exact(content: &str, pattern: &str) -> Vec<Span> {
    content
        .match_indices(pattern)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

/// The places where each line of a window is the line of `pattern`, after `form` changed both. `form` gets the number
/// of the line in the window, the number of lines and the line.
fn find_lines(
    content: &str,
    pattern: &str,
    form: impl Fn(usize, usize, &str) -> &str,
) -> Vec<Span> {
    let pattern: Vec<_> = pattern.split('\n').collect();
    let count = pattern.len();
    let wanted: Vec<_> = pattern
        .iter()
        .enumerate()
        .map(|(at, line)| form(at, count, line))
        .collect();
    find_windows(content, count, |window| {
        window
            .iter()
            .zip(&wanted)
            .enumerate()
            .all(|(at, (line, wanted))| form(at, count, line) == *wanted)
    })
}

/// The places of all windows of `count` lines that `accept` takes. The line break after the window is not in it.
fn find_windows(content: &str, count: usize, accept: impl Fn(&[&str]) -> bool) -> Vec<Span> {
    let content_lines: Vec<_> = content.split('\n').collect();
    let mut starts = Vec::with_capacity(content_lines.len() + 1);
    let mut at = 0;
    for line in &content_lines {
        starts.push(at);
        at += line.len() + 1;
    }
    starts.push(at);
    let windows = content_lines.windows(count).enumerate();
    windows
        .filter(|(_, window)| accept(window))
        .map(|(first, _)| starts[first]..content.len().min(starts[first + count] - 1))
        .collect()
}

fn is_blank_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

fn find_whitespace_normalized(content: &str, pattern: &str) -> Vec<Span> {
    static RUN: LazyLock<Regex> = LazyLock::new(|| regex(r"[ \t]+"));
    let normalized = RUN.replace_all(content, " ");
    let found = find_exact(&normalized, &RUN.replace_all(pattern, " "));
    if found.is_empty() {
        return found;
    }
    map_whitespace_spans(content.as_bytes(), normalized.as_bytes(), &found)
}

/// `_map_normalized_positions`. It works on bytes, because only spaces and tabs changed.
fn map_whitespace_spans(original: &[u8], normalized: &[u8], found: &[Span]) -> Vec<Span> {
    let mut places = Vec::with_capacity(original.len());
    let mut at = 0;
    while places.len() < original.len() && at < normalized.len() {
        let here = places.len();
        places.push(at);
        if original[here] == normalized[at] {
            at += 1;
        } else if is_blank_byte(original[here]) && normalized[at] == b' ' {
            let next = original.get(here + 1);
            at += usize::from(next.is_some_and(|next| !is_blank_byte(*next)));
        }
    }
    places.resize(original.len(), normalized.len());

    let first_at = |place: usize| places.partition_point(|at| *at < place);
    let map = |span: &Span| {
        let start = first_at(span.start);
        let last = first_at(span.end);
        let is_mapped = last > 0 && places[last - 1] == span.end - 1;
        let mut end = if is_mapped { last } else { start + span.len() };
        // A space after the match separates words and stays, if the match itself does not end with one.
        if span.end < normalized.len() && normalized[span.end - 1] == b' ' {
            end += original[end.min(original.len())..]
                .iter()
                .take_while(|byte| is_blank_byte(**byte))
                .count();
        }
        start..end.min(original.len())
    };
    found.iter().map(map).collect()
}

/// `_strategy_whitespace_collapsed`: for a text that somebody wrapped at other places. A pattern with white space at an
/// end is not for it, because the whole run of the file there would go.
fn find_whitespace_collapsed(content: &str, pattern: &str) -> Vec<Span> {
    if pattern != strip(pattern) {
        return Vec::new();
    }
    // For each run: its place in the collapsed text, and how many bytes went away up to its end.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut gone = 0;
    let collapsed = collapse(content, |start, length| {
        if length > 1 {
            runs.push((start - gone, gone + length - 1));
            gone += length - 1;
        }
    });
    let to_original = |place: usize| {
        let before = runs.partition_point(|(start, _)| *start < place);
        place + before.checked_sub(1).map_or(0, |last| runs[last].1)
    };
    find_exact(&collapsed, &collapse(pattern, |_, _| {}))
        .into_iter()
        .map(|span| to_original(span.start)..to_original(span.end))
        .collect()
}

/// Each run of white space becomes one space. `seen` gets the place and the length of each run.
fn collapse(text: &str, mut seen: impl FnMut(usize, usize)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let words = rest.find(is_space).unwrap_or(rest.len());
        out.push_str(&rest[..words]);
        let rest = &rest[words..];
        let run = rest.len() - strip_start(rest).len();
        if run > 0 {
            out.push(' ');
            seen(at + words, run);
        }
        at += words + run;
    }
    out
}

fn find_unicode_normalized(content: &str, pattern: &str) -> Vec<Span> {
    let (normal_content, normal_pattern) = (unicode_normalize(content), unicode_normalize(pattern));
    if normal_content == content && normal_pattern == pattern {
        return Vec::new();
    }
    let mut found = Exact.find(&normal_content, &normal_pattern);
    if found.is_empty() {
        found = LineTrimmed.find(&normal_content, &normal_pattern);
    }
    if found.is_empty() {
        return found;
    }
    // The place of each character in the content and in its normal form.
    let mut places = Vec::with_capacity(content.len());
    let mut normal = 0;
    for (at, ch) in content.char_indices() {
        places.push((at, normal));
        normal += ascii_form(ch).map_or(ch.len_utf8(), str::len);
    }
    places.push((content.len(), normal));
    let place_of = |normal: usize| places.partition_point(|place| place.1 < normal);
    found
        .into_iter()
        .filter_map(|span| {
            let start = place_of(span.start);
            let is_start = start + 1 < places.len() && places[start].1 == span.start;
            let end = place_of(span.end).max(start).min(places.len() - 1);
            is_start.then(|| places[start].0..places[end].0)
        })
        .collect()
}

fn ratio(old: &str, new: &str) -> f64 {
    let (old, new): (Vec<_>, Vec<_>) = (old.chars().collect(), new.chars().collect());
    SequenceMatcher::new(&old, &new).ratio()
}

/// `_strategy_block_anchor`: the first and the last line have to be there, and the lines between them have to be similar.
fn find_block_anchor(content: &str, pattern: &str) -> Vec<Span> {
    let pattern = unicode_normalize(pattern);
    let pattern: Vec<_> = pattern.split('\n').collect();
    let count = pattern.len();
    let [first, middle @ .., last] = pattern.as_slice() else {
        return Vec::new();
    };
    let (first, last, middle) = (strip(first), strip(last), middle.join("\n"));
    let normal = unicode_normalize(content);
    let normal: Vec<_> = normal.split('\n').collect();
    let is_anchored = |window: &[&str]| {
        window.first().is_some_and(|line| strip(line) == first)
            && window.last().is_some_and(|line| strip(line) == last)
    };
    let anchored: Vec<_> = normal.windows(count).map(is_anchored).collect();
    let is_only_one = anchored.iter().filter(|is_anchored| **is_anchored).count() == 1;
    let threshold = if is_only_one { 0.50 } else { 0.70 };
    let similar: Vec<_> = anchored
        .iter()
        .enumerate()
        .map(|(at, is_anchored)| {
            *is_anchored
                && (count == 2
                    || ratio(&normal[at + 1..at + count - 1].join("\n"), &middle) >= threshold)
        })
        .collect();
    let mut similar = similar.into_iter();
    // The places come from the content itself, where a dash is one character.
    let all = find_windows(content, count, |_| true);
    all.into_iter()
        .filter(|_| similar.next().unwrap_or(false))
        .collect()
}

/// `_strategy_context_aware`: each line of the pattern that is not blank has to be similar to the line at its place.
fn find_context_aware(content: &str, pattern: &str) -> Vec<Span> {
    fn is_similar(old: &str, new: &str) -> bool {
        let (old_length, new_length) = (length(old), length(new));
        if 3 * old_length.min(new_length) < 2 * old_length.max(new_length) {
            return false;
        }
        old == new || ratio(old, new) >= 0.80
    }
    let pattern: Vec<_> = pattern.split('\n').map(strip).collect();
    let (Some(first), Some(last)) = (pattern.first(), pattern.last()) else {
        return Vec::new();
    };
    find_windows(content, pattern.len(), |window| {
        window
            .first()
            .is_some_and(|line| is_similar(first, strip(line)))
            && window
                .last()
                .is_some_and(|line| is_similar(last, strip(line)))
            && pattern
                .iter()
                .zip(window)
                .all(|(wanted, line)| wanted.is_empty() || is_similar(wanted, strip(line)))
    })
}

/// `boundary_note`: the note for an edit whose place is only similar to the text of the model.
pub(crate) fn boundary_note(strategies: &[Strategy], target: &str, place: &str) -> Option<String> {
    let mut used: Vec<&str> = Vec::new();
    for strategy in strategies
        .iter()
        .filter(|strategy| strategy.is_similarity())
    {
        if !used.contains(&strategy.name()) {
            used.push(strategy.name());
        }
    }
    (!used.is_empty()).then(|| {
        format!(
            "Non-exact match (strategy: {}){place}. The edit span was located \
             approximately, not matched to {target} literal boundaries — review the diff below to \
             confirm the change landed exactly where intended (a shifted boundary can duplicate or \
             drop a line just outside the edited region).",
            used.join(", ")
        )
    })
}

/// `is_already_applied`: the model sent an edit again that is in the file.
pub(crate) fn is_already_applied(content: &str, old: &str, new: &str) -> bool {
    length(strip(new)) >= 8 && content.contains(new) && (old == new || !content.contains(old))
}

fn matched_regions(content: &str, found: &[Span]) -> String {
    found.iter().map(|span| &content[span.clone()]).collect()
}

fn format_match_locations(content: &str, found: &[Span]) -> String {
    const MOST: usize = 5;
    let mut rows = Vec::new();
    for span in found.iter().take(MOST) {
        let line = content[..span.start].matches('\n').count() + 1;
        let start = content[..span.start].rfind('\n').map_or(0, |at| at + 1);
        let end = content[start..]
            .find('\n')
            .map_or(content.len(), |at| start + at);
        let snippet = strip(&content[start..end]);
        if length(snippet) > 80 {
            rows.push(format!("  L{line}: {}...", first_chars(snippet, 77)));
        } else {
            rows.push(format!("  L{line}: {snippet}"));
        }
    }
    if let Some(more @ 1..) = found.len().checked_sub(MOST) {
        rows.push(format!("  ... and {more} more"));
    }
    rows.join("\n")
}

/// `fuzzy_find_and_replace`. `notes` gets what the model should know about a repair of its text.
///
/// # Errors
///
/// Why nothing was replaced.
pub(crate) fn find_and_replace(
    content: &str,
    old: &str,
    new: &str,
    replace_all: bool,
    endings: Endings<'_>,
    notes: &mut Vec<String>,
) -> Result<Replaced, NotReplaced> {
    if old.is_empty() {
        return Err(EMPTY_ERROR.to_owned().into());
    }
    if is_blank(old) {
        return Err(BLANK_ERROR.to_owned().into());
    }
    let (old, new, repair_note) = escapes::repair(old, new, content)?;
    if old == new {
        return Err(IDENTICAL_STRINGS_ERROR.to_owned().into());
    }
    let edit = Edit {
        content,
        replace_all,
        endings,
    };
    let mut result = edit.run(&old, &new, &PRECISE);
    let mut miss_suffix = "";
    if result.is_none() {
        let stripped = without_gutter(content, &old).map_err(NotReplaced::Raised)?;
        if let Some((stripped, strategies)) = stripped {
            miss_suffix = GUTTER_MISS_SUFFIX;
            let new = without_gutter_too(&stripped, &new)?;
            result = edit.run(&stripped, &new, strategies);
            if let Some(Ok(_)) = result {
                notes.push(GUTTER_STRIPPED_NOTE.to_owned());
            }
        } else {
            result = edit.run(&old, &new, &SIMILAR);
        }
    }
    let Some(result) = result else {
        return Err(format!("{NO_MATCH_ERROR}{miss_suffix}").into());
    };
    if result.is_ok() {
        notes.extend(repair_note.map(str::to_owned));
    }
    Ok(result?)
}

/// The first strategy that finds something, and its places.
fn first_found(content: &str, old: &str, strategies: &[Strategy]) -> Option<(Strategy, Vec<Span>)> {
    strategies
        .iter()
        .map(|strategy| (*strategy, strategy.find(content, old)))
        .find(|(_, found)| !found.is_empty())
}

#[derive(Clone, Copy)]
struct Edit<'e> {
    content: &'e str,
    replace_all: bool,
    endings: Endings<'e>,
}

impl Edit<'_> {
    /// `_run_strategy_chain`: nothing if no strategy finds a place.
    fn run(
        self,
        old: &str,
        new: &str,
        strategies: &[Strategy],
    ) -> Option<Result<Replaced, String>> {
        let (strategy, found) = first_found(self.content, old, strategies)?;
        Some(self.replace(old, new, strategy, &found))
    }

    /// More than one place needs `replace_all`, and also then only for an exact match.
    fn check_count(self, strategy: Strategy, found: &[Span]) -> Result<(), String> {
        let count = found.len();
        if count > 1 && !self.replace_all {
            return Err(format!(
                "Found {count} matches for old_string. Provide more context to make it unique, or use \
                 replace_all=True. Matches:\n{}",
                format_match_locations(self.content, found)
            ));
        }
        if count > 1 && strategy.is_similarity() {
            return Err(format!(
                "Found {count} approximate matches via the '{}' strategy; replace_all only applies to exact \
                 matches. Provide the precise text (whitespace included) so an exact/line-trimmed match can be made.",
                strategy.name()
            ));
        }
        Ok(())
    }

    fn replace(
        self,
        old: &str,
        new: &str,
        strategy: Strategy,
        found: &[Span],
    ) -> Result<Replaced, String> {
        self.check_count(strategy, found)?;
        if strategy != Exact
            && let Some(error) = detect_escape_drift(self.content, found, old, new)
        {
            return Err(error);
        }
        let new = unescape_new_string(new, self.content, found, old);
        let plan = (strategy == UnicodeNormalized).then(|| UnicodePlan::new(old, &new));
        let shape = (strategy != Exact).then_some(Shape { old, plan });
        Ok(Replaced {
            content: self.splice(found, &new, shape.as_ref()),
            count: found.len(),
            strategy,
        })
    }

    /// `_apply_replacements`: from the end to the start, so that the places before stay right.
    fn splice(self, found: &[Span], new: &str, shape: Option<&Shape<'_>>) -> String {
        let content = self.content;
        let mut result = content.to_owned();
        let mut right_start = content.len();
        let mut found = found.to_vec();
        found.sort_by_key(|span| span.start);
        for Range { mut start, mut end } in found.into_iter().rev() {
            let mut text = new.to_owned();
            if let Some(shape) = shape {
                let region = &content[start..end];
                if let Some(plan) = &shape.plan {
                    text = plan.keep_unicode(region, text);
                }
                if !starts_in_line(content, start..end) {
                    text = reindent(region, shape.old, text);
                }
            }
            // A line feed at the start of the match brings its carriage return with it.
            if end > start && content[..start].ends_with('\r') && content[start..].starts_with('\n')
            {
                start -= 1;
            }
            if end > right_start {
                end = right_start;
                // The replacement on the right starts with the line feed of this carriage return.
                if result[end..].starts_with("\r\n") && text.ends_with('\r') {
                    text.pop();
                }
            }
            match self.endings {
                Endings::Keep => text = line_endings::with_local(content, start, end, &text, None),
                Endings::KeepLines(kept) => {
                    (start, end, text) = edit_paired_rows(content, start, end, text, kept);
                }
            }
            right_start = start;
            result.replace_range(start..end, &text);
        }
        result
    }
}

/// How a replacement follows the text of the file where the match was not exact.
struct Shape<'s> {
    old: &'s str,
    plan: Option<UnicodePlan>,
}

/// `_paired_row_edit`: takes the line break after the last row too, whatever the start of the match is.
fn edit_paired_rows(
    content: &str,
    start: usize,
    mut end: usize,
    mut text: String,
    kept: &[Option<usize>],
) -> (usize, usize, String) {
    let rest = &content[end..];
    let taken = if rest.starts_with("\r\n") {
        2
    } else {
        usize::from(rest.starts_with('\n'))
    };
    if taken > 0 {
        end += taken;
        if kept.is_empty() {
            let line_start = content[..start].rfind('\n').map_or(0, |at| at + 1);
            if content[line_start..start].bytes().all(is_blank_byte) {
                return (line_start, end, String::new());
            }
            // The rest of the first row keeps its own ending, not the one of the last row that goes.
            let first_line = content[start..end]
                .split_inclusive('\n')
                .next()
                .unwrap_or("");
            let ending = if first_line.ends_with("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            return (start, end, ending.to_owned());
        }
        text.push('\n');
    }
    let text = line_endings::with_local(content, start, end, &text, Some(kept));
    (start, end, text)
}

// The numbers of `read_file` before each line.

type Strategies = &'static [Strategy];

static GUTTER_LINE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?m)^(\d+)\|"));

/// `_strip_line_number_gutter`: the text without its line numbers. Nothing if it is no true copy: each line that is not
/// blank needs a number, and the numbers have no gap.
///
/// # Errors
///
/// The error of `int` for a number with too many digits.
fn strip_gutter(text: &str, least: usize) -> Result<Option<String>, String> {
    let mut stripped = Vec::new();
    let mut expected: Option<String> = None;
    let mut numbered = 0;
    for line in text.split('\n') {
        if let Some(number) = GUTTER_LINE.captures(line) {
            stripped.push(&line[number[0].len()..]);
            let number = number_of_digits(&number[1])?;
            if expected.is_some() && expected != number {
                return Ok(None);
            }
            expected = number;
            numbered += 1;
        } else if is_blank(line) {
            stripped.push(line);
        } else {
            return Ok(None);
        }
        expected = expected.as_deref().map(next_number);
    }
    Ok((numbered >= least).then(|| stripped.join("\n")))
}

/// `_gutter_stripped_old`: `old` without its line numbers, and how to search for it. One line alone has to be a whole
/// line of the file, or `2|4` would find the end of `a = 4`. A similar place is not enough for a text that is already a
/// guess.
///
/// # Errors
///
/// Those of [`strip_gutter`].
fn without_gutter(content: &str, old: &str) -> Result<Option<(String, Strategies)>, String> {
    let Some(stripped) = strip_gutter(old, 1)? else {
        return Ok(None);
    };
    if is_blank(&stripped) || GUTTER_LINE.is_match(content) {
        return Ok(None);
    }
    let strategies: Strategies = if strip_gutter(old, 2)?.is_none() {
        &[LineTrimmed]
    } else {
        &PRECISE
    };
    Ok(Some((stripped, strategies)))
}

/// The start of `_gutter_recovery`: `new` without its line numbers, for an `old` that had some.
fn without_gutter_too(old: &str, new: &str) -> Result<String, NotReplaced> {
    let new = match strip_gutter(new, 1).map_err(NotReplaced::Raised)? {
        Some(stripped) => stripped,
        None if GUTTER_LINE.is_match(new) => {
            return Err(GUTTER_NEW_STRING_ERROR.to_owned().into());
        }
        None => new.to_owned(),
    };
    if old == new {
        return Err(IDENTICAL_STRINGS_ERROR.to_owned().into());
    }
    Ok(new)
}

// The signs of a text that was escaped one time too often.

/// `_detect_escape_drift`: the error for a `new_string` that has escapes the file does not have.
fn detect_escape_drift(content: &str, found: &[Span], old: &str, new: &str) -> Option<String> {
    let has_quotes = new.contains("\\'") || new.contains("\\\"");
    if !has_quotes && !old.contains('\\') {
        return None;
    }
    let regions = matched_regions(content, found);
    for (suspect, plain) in [("\\'", "'"), ("\\\"", "\"")] {
        if new.contains(suspect) && old.contains(suspect) && !regions.contains(suspect) {
            return Some(format!(
                "Escape-drift detected: old_string and new_string contain the literal sequence {} but the matched \
                 region of the file does not. This is almost always a tool-call serialization artifact where an \
                 apostrophe or quote got prefixed with a spurious backslash. Re-read the file with read_file and pass \
                 old_string/new_string without backslash-escaping {} characters.",
                repr(suspect),
                repr(plain)
            ));
        }
    }
    detect_newline_drift(content, found, old, new)
        .or_else(|| detect_backslash_doubling(&regions, old, new))
        .map(str::to_owned)
}

/// `_detect_newline_literal_drift`
fn detect_newline_drift(
    content: &str,
    found: &[Span],
    old: &str,
    new: &str,
) -> Option<&'static str> {
    (new.contains("\\n") && loses_line_feeds(content, found, old)).then_some(
        "Escape-drift detected: old_string contains more literal '\\\\n' sequences than the matched region of the \
         file, which has real line breaks there instead. This is almost always a tool-call serialization artifact \
         where a line break got escaped one extra time; new_string would write it as backslash + n. Re-read the file \
         with read_file and pass old_string/new_string with actual line breaks, keeping only the '\\\\n' sequences \
         that appear literally in the file.",
    )
}

/// The file has a line feed where `old` has only the two characters for it.
fn loses_line_feeds(content: &str, found: &[Span], old: &str) -> bool {
    let literals = |text: &str| text.matches("\\n").count();
    found.iter().any(|span| {
        let region = &content[span.clone()];
        region.contains('\n') && literals(old) > literals(region)
    })
}

/// Each run of backslashes is two times as long as in the file.
fn is_doubled(regions: &str, old: &str) -> bool {
    let (old_runs, file_runs) = (
        escapes::backslash_runs(old),
        escapes::backslash_runs(regions),
    );
    !old_runs.is_empty()
        && old_runs.len() == file_runs.len()
        && old_runs
            .iter()
            .zip(&file_runs)
            .all(|(old, file)| *old == file * 2)
        && (file_runs.len() >= 2 || file_runs.iter().any(|run| *run >= 2))
}

/// `_detect_backslash_doubling`
fn detect_backslash_doubling(regions: &str, old: &str, new: &str) -> Option<&'static str> {
    let is_drift = is_doubled(regions, old)
        && escapes::backslash_runs(new) != escapes::backslash_runs(regions);
    is_drift.then_some(
        "Escape-drift detected: every backslash run in old_string is exactly twice as long as in the matched region \
         of the file (e.g. the file has `\\\\` where old_string has `\\\\\\\\`). The tool-call arguments were \
         JSON-escaped one extra time; applying new_string verbatim would double every backslash in the file. Re-read \
         the file with read_file and resend old_string/new_string with the backslash counts exactly as they appear in \
         the file.",
    )
}

/// `_maybe_unescape_new_string`: `\t` and `\r` in the new text become the real sign, if the file has it at this place and
/// `old_string` has it too. In `C:\reports` it stays.
fn unescape_new_string(new: &str, content: &str, found: &[Span], old: &str) -> String {
    let mut out = new.to_owned();
    if !new.contains("\\t") && !new.contains("\\r") {
        return out;
    }
    for (literal, control) in unescapable(&matched_regions(content, found), old) {
        out = out.replace(literal, control);
    }
    out
}

/// The escapes that `_maybe_unescape_new_string` changes, and their signs.
fn unescapable(regions: &str, old: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let has_lone_return = old.replace("\r\n", "").contains('\r');
    [
        ("\\t", "\t", old.contains('\t')),
        ("\\r", "\r", has_lone_return),
    ]
    .into_iter()
    .filter(move |(literal, control, is_typed)| {
        regions.contains(control) && (old.contains(literal) || *is_typed)
    })
    .map(|(literal, control, _)| (literal, control))
}

// The form of the replacement.

fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn first_meaningful_line(text: &str) -> Option<&str> {
    text.split('\n').find(|line| !is_blank(line))
}

/// `_match_starts_mid_line`: something else is before the first line of the match that is not blank.
fn starts_in_line(content: &str, span: Span) -> bool {
    let mut line_start = span.start;
    for line in content[span].split('\n') {
        if !is_blank(line) {
            let start = content[..line_start].rfind('\n').map_or(0, |at| at + 1);
            return !content[start..line_start]
                .trim_matches([' ', '\t', '\r'])
                .is_empty();
        }
        line_start += line.len() + 1;
    }
    false
}

/// The indentation of the first line of the model and of the file, if they differ.
fn indents<'t>(region: &'t str, old: &'t str) -> Option<(&'t str, &'t str)> {
    let old = indent(first_meaningful_line(old)?);
    let file = indent(first_meaningful_line(region)?);
    (old != file).then_some((old, file))
}

/// `_reindent_replacement`: the indentation of the model becomes the one of the file.
fn reindent(region: &str, old: &str, new: String) -> String {
    let Some((old_indent, file_indent)) = indents(region, old) else {
        return new;
    };
    if new.is_empty() {
        return new;
    }
    let lines: Vec<_> = new
        .split('\n')
        .map(|line| {
            if is_blank(line) {
                line.to_owned()
            } else {
                let rest = line.strip_prefix(old_indent);
                let rest = rest.unwrap_or_else(|| line.trim_start_matches([' ', '\t']));
                format!("{file_indent}{rest}")
            }
        })
        .collect();
    lines.join("\n")
}

/// `_unicode_edit_plan`: what the edit changes, without the place in the file.
struct UnicodePlan {
    old: String,
    new: Vec<char>,
    codes: Vec<Opcode>,
}

impl UnicodePlan {
    fn new(old: &str, new: &str) -> Self {
        let old = unicode_normalize(old);
        let old_chars: Vec<_> = old.chars().collect();
        let new: Vec<_> = new.chars().collect();
        let codes = SequenceMatcher::new(&old_chars, &new).opcodes();
        Self { old, new, codes }
    }

    /// `_preserve_unicode_in_replacement`: the dashes and quotes of the file stay where the edit does not change them.
    fn keep_unicode(&self, region: &str, new: String) -> String {
        if self.old != unicode_normalize(region) {
            return new;
        }
        let region: Vec<_> = region.chars().collect();
        let mut places = Vec::with_capacity(region.len() + 1);
        let mut at = 0;
        for ch in &region {
            places.push(at);
            at += ascii_form(*ch).map_or(1, str::len);
        }
        places.push(at);
        let mut out = String::new();
        for code in &self.codes {
            if code.tag == Tag::Equal {
                let start = places.partition_point(|at| *at <= code.old.0) - 1;
                let end = places
                    .partition_point(|at| *at < code.old.1)
                    .max(start)
                    .min(region.len());
                out.extend(&region[start..end]);
            } else if code.tag != Tag::Delete {
                out.extend(&self.new[code.new.0..code.new.1]);
            }
        }
        out
    }
}

// The hint after a search without a result.

/// `_visualize_whitespace`
fn show_whitespace(line: &str) -> String {
    let indent = indent(line);
    format!(
        "{}{}",
        indent.replace('\t', "→").replace(' ', "·"),
        &line[indent.len()..]
    )
}

/// `find_closest_lines`: the lines that are most similar to the first line of the search, with their numbers.
fn find_closest_lines(old: &str, content: &str) -> String {
    const AROUND: usize = 2;
    const MOST: usize = 3;
    let (old_lines, content_lines): (Vec<_>, Vec<_>) =
        (lines(old).collect(), lines(content).collect());
    let anchor = old_lines
        .iter()
        .map(|line| strip(line))
        .find(|line| !line.is_empty());
    let (Some(anchor), Some(first)) = (anchor, old_lines.first()) else {
        return String::new();
    };
    let anchor_chars: Vec<_> = anchor.chars().collect();
    let mut scored: Vec<_> = content_lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !is_blank(line))
        .map(|(at, line)| {
            let line: Vec<_> = strip(line).chars().collect();
            (SequenceMatcher::new(&anchor_chars, &line).ratio(), at)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.retain(|(score, _)| *score > 0.3);
    scored.truncate(MOST);
    let Some((_, best)) = scored.first() else {
        return String::new();
    };

    let mut seen = HashSet::new();
    let mut parts = Vec::new();
    for (_, at) in &scored {
        let start = at.saturating_sub(AROUND);
        let end = content_lines.len().min(at + old_lines.len() + AROUND);
        if seen.insert((start, end)) {
            let rows: Vec<_> = (start..end)
                .map(|at| format!("{:4}| {}", at + 1, content_lines[at]))
                .collect();
            parts.push(rows.join("\n"));
        }
    }
    let hint = parts.join("\n---\n");
    let best = content_lines[*best];
    if strip(best) == anchor && best != *first {
        return format!(
            "{hint}\n\nWhitespace difference detected (→ = tab, · = space):\n  file has: {}\n  you sent: {}\n\
             Use the exact whitespace shown in 'file has'.",
            show_whitespace(best),
            show_whitespace(first)
        );
    }
    hint
}

/// `format_no_match_hint`: only for an edit that found nothing. After another error, it would mislead.
pub(crate) fn no_match_hint(error: &str, old: &str, content: &str) -> String {
    if !error.starts_with("Could not find") {
        return String::new();
    }
    let hint = find_closest_lines(old, content);
    if hint.is_empty() {
        hint
    } else {
        format!("\n\nDid you mean one of these sections?\n{hint}")
    }
}
