//! Cuts a long text into messages that each look right alone. It is all of `gateway/platforms/base_chunking.py` of
//! Hermes and the part "Fence-Aware Markdown Chunking" of `gateway/platforms/helpers.py`.
//!
//! A block of code that a cut divides gets an end and a new start. A table stays in one message when it fits there.
//! All places in a text are bytes.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Result,
    fences::FENCE,
    pattern::Pattern,
    python_text::{after_letters, is_blank, len, lines, lstrip, rstrip, strip, words},
};
use crate::rules::{
    Answer, Call, Rule,
    live::Live,
    values::{Object, Tuple},
};

/// Room for the number of a part, such as ` \(12/34\)`.
const NUMBER_ROOM: i64 = 12;
const FENCE_END: &str = "\n```";

pub const COUNTS: &[&str] = &[
    "builtins:len",
    "gateway.platforms.base:utf16_len",
    "plugins.platforms.matrix.adapter:_utf8_len",
];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.base_chunking:chunk_markdown_message",
        COUNTS,
        |call| {
            let (text, most): (String, i64) = (call.get("content")?, call.get("max_length")?);
            Answer::of(&messages(&text, most, Measure::of(call, "len_fn")?))
        },
    ),
    Rule::plain(
        "gateway.platforms.base_chunking:_open_link_bracket",
        &[],
        |call| {
            let text: String = call.get("text")?;
            Some(place(&text, open_link(&text)).into())
        },
    ),
    flow!(
        "gateway.platforms.base:_custom_unit_to_cp",
        COUNTS,
        |call, s: String, budget: i64| async { Ok(len(start(call, "len_fn", &s, budget).await?)) }
    ),
    flow!(
        "gateway.platforms.helpers:_cp_budget",
        COUNTS,
        |call, budget: Value| async {
            if Measure::of(call, "len_fn") == Some(Measure::Letters) {
                return Ok(budget);
            }
            let text = Live::argument(call, "text");
            let find = text.other("gateway.platforms.base:_custom_unit_to_cp");
            find.call("", (&text, budget, text.given("len_fn"))).await
        }
    ),
    Rule::plain("gateway.platforms.base:utf16_len", &[], |call| {
        Some(Measure::Utf16.size(&call.get::<String>("s")?).into())
    }),
    Rule::plain(
        "gateway.platforms.base:_prefix_within_utf16_limit",
        &[],
        |call| {
            let (text, most): (String, i64) = (call.get("s")?, call.get("limit")?);
            Some(Measure::Utf16.start(&text, most).into())
        },
    ),
    flow!(
        "gateway.platforms.base:fit_prefix",
        COUNTS,
        |call, text: String, budget: i64, suffix: String| async {
            let start = start(call, "measure", &text, budget).await?;
            Ok(if start.len() == text.len() {
                text
            } else {
                start.to_owned() + &suffix
            })
        }
    ),
    Rule::plain(
        "gateway.platforms.helpers:split_text_fence_aware",
        COUNTS,
        |call| {
            let (text, most): (String, i64) = (call.get("text")?, call.get("limit")?);
            let measure = Measure::of(call, "len_fn")?;
            let has_paragraphs = call.get("prefer_paragraphs")?;
            let parts = split(&text, most, measure, has_paragraphs);
            Answer::of(&if call.get("balance_fences")? {
                with_whole_blocks(parts)
            } else {
                parts
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.helpers:balance_fences_across_chunks",
        &[],
        |call| Answer::of(&with_whole_blocks(call.get("chunks")?)),
    ),
    Rule::plain("gateway.platforms.helpers:fence_state_after", &[], |call| {
        let (text, language): (String, String) = (call.get("text")?, call.get("lang")?);
        let before = call.get::<bool>("in_code")?.then_some(language.as_str());
        // A text without a sign keeps the language that the caller gave, also outside of a block.
        let has_sign = text.split('\n').any(|line| strip(line).starts_with(FENCE));
        let after = open_language(&text, before);
        Answer::of(&Tuple {
            items: match after {
                Some(language) => (true, language),
                None if has_sign => (false, String::new()),
                None => (false, language),
            },
        })
    }),
    Rule::plain("gateway.platforms.helpers:table_row_start", &[], |call| {
        let (text, cut): (String, usize) = (call.get("text")?, call.get("split_at")?);
        if cut > len(&text) {
            return Some(cut.into());
        }
        let start = start_of_row(&text, after_letters(&text, cut));
        Some(len(&text[..start]).into())
    }),
    Rule::plain(
        "gateway.platforms.helpers:table_header_to_repeat",
        COUNTS,
        |call| {
            let (part, rest): (String, String) = (call.get("chunk")?, call.get("rest")?);
            let measure = Measure::of(call, "len_fn")?;
            Answer::of(&head_to_repeat(
                &part,
                &rest,
                call.get("max_units")?,
                measure,
            ))
        },
    ),
    Rule::plain("gateway.platforms.helpers:is_table_row", &[], |call| {
        Some(is_row(&call.get::<String>("line")?).into())
    }),
    Rule::plain(
        "gateway.platforms.helpers:text_has_unclosed_fence",
        &[],
        |call| Some(has_open_block(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "gateway.platforms.helpers:text_ends_with_table_row",
        &[],
        |call| Some(ends_with_row(&call.get::<String>("text")?).into()),
    ),
    Rule::plain("gateway.platforms.helpers:is_fence_atom", &[], |call| {
        Some(is_code(&call.get::<String>("text")?).into())
    }),
    Rule::plain("gateway.platforms.helpers:is_table_atom", &[], |call| {
        Some(is_table(&call.get::<String>("text")?).into())
    }),
    Rule::plain(
        "gateway.platforms.helpers:split_at_paragraph_boundary",
        COUNTS,
        |call| {
            let (text, most): (String, i64) = (call.get("text")?, call.get("max_chars")?);
            let (head, rest) = cut_at_paragraph(&text, most, Measure::of(call, "len_fn")?);
            Answer::of(&Tuple {
                items: (head, rest),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.helpers:split_markdown_atoms",
        &[],
        |call| Answer::of(&blocks(&call.get::<String>("text")?)),
    ),
    Rule::plain(
        "gateway.platforms.helpers:infer_block_separator",
        &[],
        |call| {
            let (before, after): (String, String) =
                (call.get("prev_chunk")?, call.get("next_chunk")?);
            Some(between(&before, &after).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.helpers:merge_streaming_fences",
        &[],
        |call| Answer::of(&joined_blocks(&call.get::<Vec<String>>("chunks")?)),
    ),
    Rule::plain(
        "gateway.platforms.helpers:greedy_pack_blocks",
        COUNTS,
        |call| {
            // Only Python can call the function that cuts a long block.
            if call.get::<Value>("overflow")? != Value::Null {
                return None;
            }
            let measure = Measure::of(call, "len_fn")?;
            let blocks: Vec<String> = call.get("blocks")?;
            let between: String = call.get("sep")?;
            Answer::of(&packed(blocks, call.get("max_length")?, measure, &between))
        },
    ),
];

fn place(text: &str, at: Option<usize>) -> i64 {
    at.map_or(-1, |at| letters(&text[..at]))
}

fn letters(text: &str) -> i64 {
    count(len(text))
}

/// A text is never so long that its size does not fit.
fn count(size: usize) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

fn at_least_zero(size: i64) -> usize {
    usize::try_from(size).unwrap_or_default()
}

/// The longest start of the text that is not larger than `most`. The function that counts can be one that only Python
/// has.
async fn start<'a>(call: &Call, count: &str, text: &'a str, most: i64) -> Result<&'a str> {
    if let Some(measure) = Measure::of(call, count) {
        return Ok(measure.start(text, most));
    }
    let count = Live::argument(call, count);
    if count.call::<i64>("", [text]).await? <= most {
        return Ok(text);
    }
    let (mut low, mut high) = (0, len(text));
    while low < high {
        let middle = (low + high).div_ceil(2);
        let start = &text[..after_letters(text, middle)];
        if count.call::<i64>("", [start]).await? <= most {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    Ok(&text[..after_letters(text, low)])
}

/// How a chat app counts the size of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Measure {
    /// `len`: code points.
    #[default]
    Letters,
    /// `utf16_len`: an emoji counts as two, as Telegram does it.
    Utf16,
    /// `_utf8_len` of Matrix.
    Bytes,
}

impl Measure {
    /// The function that Hermes gives as this argument. `None` is a function that only Python has. The rule needs
    /// [`COUNTS`].
    pub fn of(call: &Call, name: &str) -> Option<Self> {
        Self::from(call, call.get::<Option<Object>>(name)?.as_ref())
    }

    pub(super) fn from(call: &Call, function: Option<&Object>) -> Option<Self> {
        let Some(function) = function else {
            return Some(Self::Letters);
        };
        let is = |name| {
            call.need::<Object>(name)
                .is_some_and(|known| known == *function)
        };
        if is(COUNTS[0]) {
            Some(Self::Letters)
        } else if is(COUNTS[1]) {
            Some(Self::Utf16)
        } else if is(COUNTS[2]) {
            Some(Self::Bytes)
        } else {
            None
        }
    }

    pub fn size(self, text: &str) -> i64 {
        count(match self {
            Self::Letters => len(text),
            Self::Utf16 => text.chars().map(char::len_utf16).sum(),
            Self::Bytes => text.len(),
        })
    }

    /// The longest start of the text that is not larger than `most`.
    pub fn start(self, text: &str, most: i64) -> &str {
        let mut size = 0;
        let end = text.char_indices().find(|(_, letter)| {
            size += match self {
                Self::Letters => 1,
                Self::Utf16 => count(letter.len_utf16()),
                Self::Bytes => count(letter.len_utf8()),
            };
            size > most
        });
        end.map_or(text, |(end, _)| &text[..end])
    }
}

/// The messages for a text. With more than one, each has its number at the end, such as ` (1/3)`.
pub fn messages(text: &str, most: i64, measure: Measure) -> Vec<String> {
    let size = |text: &str| measure.size(text);
    if size(text) <= most {
        return vec![text.to_owned()];
    }
    let (room, mut parts, mut rest) = (most - NUMBER_ROOM, Vec::new(), text);
    // What the last cut divided: a block of code with its language, or a table with its head.
    let (mut language, mut head, mut is_in_line) = (None::<String>, None::<String>, false);
    while !rest.is_empty() {
        let before = match (&head, &language) {
            (Some(head), _) => format!("{head}\n"),
            (None, Some(language)) => format!("{FENCE}{language}\n"),
            (None, None) => String::new(),
        };
        if size(&before) + size(rest) <= room {
            let has_end = language.is_none() || open_language(rest, language.as_deref()).is_none();
            let end = if has_end { "" } else { FENCE_END };
            parts.push([&before, rest, end].concat());
            break;
        }
        // A very small limit must not stop the work.
        let free = match room - size(&before) - size(FENCE_END) {
            free if free < 1 => (most.div_euclid(2)).max(1),
            free => free,
        };
        let mut cut = cut_between_words(rest, free, measure);
        if open_language(&rest[..cut], language.as_deref()).is_none() {
            cut = if head.is_some() {
                let whole = before.clone() + rest;
                let start = start_of_row(&whole, before.len() + cut);
                start
                    .checked_sub(before.len())
                    .filter(|start| *start >= 1)
                    .unwrap_or(cut)
            } else {
                start_of_row(rest, cut)
            };
            cut = start_of_table(rest, cut, |table| size(table) <= room);
        }
        let (body, after) = rest.split_at(cut);
        rest = lstrip(after);
        let gap = &after[..after.len() - rest.len()];
        let part = before + body;
        language = open_language(body, language.as_deref());
        // An empty line ends the table, also when the cut is between its two line ends.
        let line_ends = gap.matches('\n').count() + usize::from(body.ends_with('\n'));
        head = if language.is_some() || line_ends > 1 {
            None
        } else {
            next_head(
                body,
                &part,
                is_in_line,
                head,
                rest,
                most.div_euclid(4),
                measure,
            )
        };
        is_in_line = line_ends == 0;
        parts.push(if language.is_some() {
            part + FENCE_END
        } else {
            part
        });
    }
    if let count @ 2.. = parts.len() {
        for (number, part) in (1..).zip(&mut parts) {
            part.extend([" (", &number.to_string(), "/", &count.to_string(), ")"]);
        }
    }
    parts
}

/// The best place to cut the text into a part of at most `free`. It is after a line or a word, and neither in a link
/// nor in a piece of code in a line.
fn cut_between_words(text: &str, free: i64, measure: Measure) -> usize {
    let region = measure.start(text, free);
    let limit = match measure {
        Measure::Letters => free,
        Measure::Utf16 | Measure::Bytes => letters(region),
    };
    let mut cut = region
        .rfind('\n')
        .filter(|at| letters(&region[..*at]) >= limit / 2)
        .or_else(|| region.rfind(' '))
        .filter(|at| *at >= 1)
        .unwrap_or_else(|| after_letters(text, at_least_zero(limit).max(1)));
    // One step back can end in the middle of the other thing, so this goes on until both are whole.
    loop {
        let part = &text[..cut];
        let space_before = |at: usize| {
            let space = part[..at].rfind([' ', '\n'])?;
            (letters(&part[..space]) > limit / 4).then_some(space)
        };
        let code = open_code(part).and_then(space_before);
        let link = open_link(part).filter(|at| *at > 0).and_then(space_before);
        match link.or(code) {
            Some(place) => cut = place,
            None => return cut,
        }
    }
}

/// The start of a piece of code in a line that has no end.
fn open_code(text: &str) -> Option<usize> {
    let signs = text.matches('`').count() - text.matches(r"\`").count();
    if signs.is_multiple_of(2) {
        return None;
    }
    let mut last = text.rfind('`')?;
    while last > 0 && text[..last].ends_with('\\') {
        last = text[..last].rfind('`')?;
    }
    (last > 0).then_some(last)
}

/// The `[` of a link that has no end. A bracket after a `\` is a plain letter.
fn open_link(text: &str) -> Option<usize> {
    let (mut start, mut is_in_address) = (None, false);
    let mut signs = text.char_indices().peekable();
    while let Some((at, sign)) = signs.next() {
        match sign {
            '\\' => {
                signs.next();
            }
            ')' if is_in_address => (start, is_in_address) = (None, false),
            _ if is_in_address => {}
            '[' => start = start.or(Some(at)),
            ']' if start.is_some() && signs.next_if(|(_, next)| *next == '(').is_some() => {
                is_in_address = true;
            }
            ']' => start = None,
            _ => {}
        }
    }
    start
}

/// `gateway.platforms.base_chunking:_next_table_header` of Hermes.
fn next_head(
    body: &str,
    part: &str,
    is_in_line: bool,
    head: Option<String>,
    rest: &str,
    most: i64,
    measure: Measure,
) -> Option<String> {
    if !is_in_line {
        return head_to_repeat(part, rest, most, measure);
    }
    // The first line of the part is the end of a line that the last cut divided.
    let after = body.split_once('\n').map_or("", |(_, after)| after);
    if head.is_some()
        && is_row(rest.split('\n').next().unwrap_or_default())
        && lines(after).into_iter().all(is_row)
    {
        return head;
    }
    head_to_repeat(after, rest, most, measure)
}

/// The block of code that is open at the end: its language, or an empty text for a block without one.
pub(super) fn open_language(text: &str, before: Option<&str>) -> Option<String> {
    let mut language = before.map(str::to_owned);
    for line in text.split('\n') {
        if let Some(tag) = strip(line).strip_prefix(FENCE) {
            language = match language {
                Some(_) => None,
                None => Some(words(tag).next().unwrap_or_default().to_owned()),
            };
        }
    }
    language
}

fn is_row(line: &str) -> bool {
    strip(line).contains('|')
}

/// The number of the head line of the table that has the line `number`. A table has a head, a line with dashes, and
/// then rows.
/// `gateway.platforms.helpers:_table_header_above` of Hermes.
fn head_above(lines: &[&str], number: usize) -> Option<usize> {
    static DASHES: Pattern = Pattern::new(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*){1,}\|?\s*$", "");
    (1..=number)
        .rev()
        .take_while(|number| is_row(lines[*number]))
        .find(|number| DASHES.is_in(lines[*number]) && is_row(lines[number - 1]))
        .map(|number| number - 1)
}

/// `gateway.platforms.helpers:_split_inside_table` of Hermes.
fn is_cut_in_table(head: &str, rest: &str) -> bool {
    let last = head.trim_end_matches('\n').rsplit('\n').next();
    let first = lstrip(rest).split('\n').next();
    last.is_some_and(is_row) && first.is_some_and(is_row)
}

/// The end of the line before the row that the cut divides, or the cut itself.
fn start_of_row(text: &str, cut: usize) -> usize {
    let Some(line_end) = text[..cut].rfind('\n').filter(|at| *at >= 1) else {
        return cut;
    };
    let after = &text[cut..];
    if after.is_empty() || after.starts_with('\n') {
        return cut;
    }
    let end = after.find('\n').map_or(text.len(), |at| cut + at);
    let lines: Vec<&str> = text[..end].split('\n').collect();
    match head_above(&lines, lines.len() - 1) {
        Some(_) => line_end,
        None => cut,
    }
}

/// The start of the table that the cut divides, when all of it fits into the next message. Or the cut itself.
/// `gateway.platforms.helpers:table_rollback_point` of Hermes.
fn start_of_table(text: &str, cut: usize, fits: impl Fn(&str) -> bool) -> usize {
    let (head, rest) = text.split_at(cut);
    if !is_cut_in_table(head, rest) {
        return cut;
    }
    let mut lines: Vec<&str> = head.split('\n').collect();
    let count = lines.len();
    // This line can be the one with the dashes.
    lines.push(lstrip(rest).split('\n').next().unwrap_or_default());
    let Some(first) = head_above(&lines, count).filter(|first| *first > 0) else {
        return cut;
    };
    let start = lines[..first].iter().map(|line| line.len() + 1).sum();
    // A head without a row never ends a message.
    if first + 2 >= count {
        return start;
    }
    let rows = text[start..].split('\n').take_while(|line| is_row(line));
    let size: usize = rows.map(|line| line.len() + 1).sum();
    let end = (start + size).min(text.len());
    if fits(text[start..end].trim_end_matches('\n')) {
        start
    } else {
        cut
    }
}

/// The head of the table for the next message, when the cut divides a table.
fn head_to_repeat(part: &str, rest: &str, most: i64, measure: Measure) -> Option<String> {
    if !is_cut_in_table(part, rest) {
        return None;
    }
    let lines: Vec<&str> = part.trim_end_matches('\n').split('\n').collect();
    let head = head_above(&lines, lines.len() - 1)?;
    let head = lines[head..=head + 1].join("\n");
    (measure.size(&head) <= most).then_some(head)
}

/// Closes a block of code at the end of a part, and opens it again in the next one.
pub(super) fn with_whole_blocks(parts: Vec<String>) -> Vec<String> {
    if parts.len() <= 1 {
        return parts;
    }
    let mut language = None::<String>;
    let whole = parts.into_iter().map(|part| {
        let before = language.take();
        language = open_language(&part, before.as_deref());
        let start = before.map_or_else(String::new, |before| format!("{FENCE}{before}\n"));
        let end = if language.is_some() { FENCE_END } else { "" };
        start + &part + end
    });
    whole.collect()
}

pub(super) fn split(text: &str, most: i64, measure: Measure, has_paragraphs: bool) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else if has_paragraphs {
        paragraphs(text, most, measure)
    } else {
        whole_lines(text, most, measure)
    }
}

/// `gateway.platforms.helpers:_chunk_newline_preferred` of Hermes.
fn whole_lines(text: &str, most: i64, measure: Measure) -> Vec<String> {
    if measure.size(text) <= most {
        return vec![text.to_owned()];
    }
    // The signs of a block of code need some room.
    let limit = if text.contains(FENCE) {
        (most - 16).max(most.div_euclid(2)).max(1)
    } else {
        most
    };
    let (mut parts, mut rest) = (Vec::new(), text);
    while measure.size(rest) > limit {
        let start = measure.start(rest, limit);
        let size = letters(start);
        let line = start
            .rfind('\n')
            .filter(|at| letters(&start[..*at]) >= size / 2);
        let (part, after) = rest.split_at(line.unwrap_or(start.len()));
        parts.push(part.to_owned());
        rest = after.trim_start_matches('\n');
    }
    if !rest.is_empty() {
        parts.push(rest.to_owned());
    }
    parts
}

fn has_open_block(text: &str) -> bool {
    let signs = text.split('\n').filter(|line| line.starts_with(FENCE));
    signs.count() % 2 == 1
}

/// `gateway.platforms.helpers:_is_pipe_row` of Hermes.
fn is_row_with_ends(line: &str) -> bool {
    let line = strip(line);
    line.starts_with('|') && line.ends_with('|')
}

fn ends_with_row(text: &str) -> bool {
    rstrip(text)
        .rsplit('\n')
        .next()
        .is_some_and(is_row_with_ends)
}

fn is_code(text: &str) -> bool {
    lstrip(text).starts_with(FENCE)
}

fn is_table(text: &str) -> bool {
    text.split('\n').next().is_some_and(is_row_with_ends)
}

/// Cuts at the last empty line, else after a sentence at the end of a line, else after a line.
fn cut_at_paragraph(text: &str, most: i64, measure: Measure) -> (&str, &str) {
    static SENTENCE_END: Pattern = Pattern::new(r"[。！？.!?]\n", "");
    if measure.size(text) <= most {
        return (text, "");
    }
    let window = measure.start(text, most);
    let empty_line = window.rfind("\n\n").filter(|at| *at > 0);
    let cut = empty_line.map(|at| at + 2).or_else(|| {
        let sentence = SENTENCE_END.all(window).last();
        sentence.map(|found| super::pattern::place(&found).end)
    });
    let line = || window.rfind('\n').filter(|at| *at > 0).map(|at| at + 1);
    text.split_at(cut.or_else(line).unwrap_or(window.len()))
}

/// The things of a text that belong together: a block of code, a table or a paragraph.
fn blocks(text: &str) -> Vec<String> {
    let (mut blocks, mut block, mut is_code) = (Vec::new(), Vec::<&str>::new(), false);
    let mut end = |block: &mut Vec<&str>| {
        let text = block.join("\n");
        block.clear();
        if !is_blank(&text) {
            blocks.push(text);
        }
    };
    for line in text.split('\n') {
        let has_sign = line.starts_with(FENCE);
        if is_code {
            block.push(line);
            if has_sign {
                is_code = false;
                end(&mut block);
            }
        } else if has_sign {
            end(&mut block);
            is_code = true;
            block.push(line);
        } else if is_blank(line) {
            end(&mut block);
        } else {
            let is_other = |last: &&str| is_row_with_ends(last) != is_row_with_ends(line);
            if block.last().is_some_and(is_other) {
                end(&mut block);
            }
            block.push(line);
        }
    }
    end(&mut block);
    blocks
}

fn between(before: &str, after: &str) -> &'static str {
    let next = lstrip(after);
    let is_row = || ends_with_row(before) && !next.is_empty() && is_table(next);
    if rstrip(before).ends_with(FENCE) || next.starts_with(FENCE) || is_row() {
        "\n"
    } else {
        "\n\n"
    }
}

/// Joins the parts of a block of code again.
fn joined_blocks(parts: &[String]) -> Vec<String> {
    let mut joined: Vec<String> = Vec::new();
    for part in parts {
        match joined.last_mut().filter(|last| has_open_block(last)) {
            Some(last) => *last = [last, between(last, part), part].concat(),
            None => joined.push(part.clone()),
        }
    }
    joined
}

/// Puts as many blocks into a part as fit.
fn packed(blocks: Vec<String>, most: i64, measure: Measure, between: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for block in blocks {
        let joined = if current.is_empty() {
            block.clone()
        } else {
            [&current, between, &block].concat()
        };
        if measure.size(&joined) <= most {
            current = joined;
            continue;
        }
        if !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        if measure.size(&block) <= most {
            current = block;
        } else {
            parts.push(block);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// `gateway.platforms.helpers:_chunk_markdown_paragraphs` of Hermes.
fn paragraphs(text: &str, most: i64, measure: Measure) -> Vec<String> {
    let size = |text: &str| measure.size(text);
    if size(text) <= most {
        return vec![text.to_owned()];
    }
    // A long block of code or a long table stays whole.
    let (mut parts, mut whole) = (Vec::<String>::new(), HashSet::new());
    let (mut current, mut current_size) = (Vec::<String>::new(), 0);
    for block in blocks(text) {
        let block_size = size(&block);
        let mut gap = if current.is_empty() { 0 } else { 2 };
        if current_size + gap + block_size > most && !current.is_empty() {
            parts.push(current.join("\n\n"));
            (current_size, gap) = (0, 0);
            current.clear();
        }
        if current.is_empty() && block_size > most && (is_code(&block) || is_table(&block)) {
            whole.insert(parts.len());
            parts.push(block);
            continue;
        }
        current.push(block);
        current_size += gap + block_size;
    }
    if !current.is_empty() {
        parts.push(current.join("\n\n"));
    }
    let mut result: Vec<String> = Vec::new();
    for (number, part) in parts.into_iter().enumerate() {
        let mut rest = part.as_str();
        if !whole.contains(&number) && !has_open_block(rest) {
            while size(rest) > most {
                let (mut head, mut after) = cut_at_paragraph(rest, most, measure);
                if head.is_empty() {
                    (head, after) = rest.split_at(after_letters(rest, at_least_zero(most)));
                }
                if head.is_empty() {
                    break; // Hermes does not end here
                }
                result.push(head.to_owned());
                rest = after;
            }
        }
        if !rest.is_empty() {
            result.push(rest.to_owned());
        }
    }
    let mut joined: Vec<String> = Vec::new();
    for part in result {
        if let Some(last) = joined.last_mut()
            && size(&[last, "\n\n", &part].concat()) <= most
        {
            last.extend(["\n\n", &part]);
        } else {
            joined.push(part);
        }
    }
    joined.retain(|part| !part.is_empty());
    joined
}
