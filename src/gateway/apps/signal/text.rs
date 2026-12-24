//! The text of an answer in the form of Signal: plain letters, and a list that says which of them are bold or code.
//!
//! All places here are bytes. Signal counts in the units of UTF-16, so the list gets those at the end.

use std::{iter, ops::Range, sync::LazyLock};

use serde_json::{Map, Value};

use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    pattern::{Captures, Pattern, group, place},
    python::{integer, repr, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
};

/// A function of the chat app for the parts of a long text.
macro_rules! app {
    ($name:literal, $($rest:tt)+) => {
        plain!(concat!("plugins.platforms.signal.adapter:SignalAdapter.", $name), &[], $($rest)+)
    };
}

type Styled = Tuple<(String, Vec<String>)>;

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.signal.signal_format:_utf16_len",
        &[],
        |call, s: String| units(&s)
    ),
    plain!(
        "plugins.platforms.signal.signal_format:_split_fenced",
        &[],
        |call, source: String| parts(&source)
    ),
    plain!(
        "plugins.platforms.signal.signal_format:_normalize_bullet_markers",
        &[],
        |call, source: String| with_bullets(&source)
    ),
    flow!(
        "plugins.platforms.signal.signal_format:_fence_tables",
        |call, source: String| async { with_tables(&Live::name(call, REALIGN), &source).await }
    ),
    flow!(
        "plugins.platforms.signal.signal_format:_fence_unfenced_tables",
        |call, text: String| async { tables_of(&Live::name(call, REALIGN), &text).await }
    ),
    flow!(
        "plugins.platforms.signal.signal_format:markdown_to_signal",
        |call, text: String| async {
            let items = for_signal(&Live::name(call, REALIGN), &text).await?;
            Ok(Tuple { items })
        }
    ),
    plain!(
        "plugins.platforms.signal.adapter:_render_mentions",
        &[],
        |call, text: String, mentions: Option<Vec<Map<String, Value>>>| {
            with_names(text, mentions.unwrap_or_default())?
        }
    ),
    app!("_utf16_offsets", |call, text: String| {
        let sizes = text.chars().map(char::len_utf16);
        let sum = sizes.scan(0, |sum, size| {
            *sum += size;
            Some(*sum)
        });
        iter::once(0).chain(sum).collect::<Vec<_>>()
    }),
    app!(
        "_styles_for_chunk",
        |call, text_styles: Vec<String>, chunk_start: i64, chunk_end: i64| {
            styles_of(&text_styles, chunk_start..chunk_end)
        }
    ),
    app!(
        "_split_signal_formatted_message",
        |call, plain_text: String, text_styles: Vec<String>, max_length: i64| {
            split(plain_text, text_styles, max_length)
        }
    ),
];

const REALIGN: &str = "agent.markdown_tables:realign_markdown_tables";
/// The letters of a line of code on the screen of a phone. Python writes a wider table as `name: value`.
const TABLE_WIDTH: i64 = 40;
/// The place for the number of a part, such as ` (2/3)`.
const NUMBER_SIZE: i64 = 10;

static MANY_LINES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\n{3,}", ""));
/// A block of code can have a shorter fence inside.
static BLOCK: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"(`{3,})[a-zA-Z0-9_+-]*\n?(.*?)\1(?!`)", "s"));
static FENCED: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"((`{3,}).*?\2(?!`))", "s"));
static BULLET: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^([ \t]{0,3})[-*+]\s+", "m"));
static HEADING: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^#{1,6}\s+", "m"));
/// The first pattern that fits wins, and no style is inside another one. Code is first, so its letters stay.
static INLINE: LazyLock<[(Pattern, &str); 6]> = LazyLock::new(|| {
    [
        (Pattern::new(r"`(.+?)`", ""), CODE),
        (Pattern::new(r"\*\*(.+?)\*\*", "s"), BOLD),
        (Pattern::new(r"__(.+?)__", "s"), BOLD),
        (Pattern::new(r"~~(.+?)~~", "s"), "STRIKETHROUGH"),
        (
            Pattern::new(r"(?<!\*)\*(?!\*| )(.+?)(?<!\*)\*(?!\*)", ""),
            "ITALIC",
        ),
        (
            Pattern::new(r"(?<!\w)_(?!_)(.+?)(?<!_)_(?!\w)", ""),
            "ITALIC",
        ),
    ]
});
const CODE: &str = "MONOSPACE";
const BOLD: &str = "BOLD";

/// The plain text of an answer and its styles.
pub(super) async fn for_signal(near: &Live<'_>, text: &str) -> Step<(String, Vec<String>)> {
    let text = MANY_LINES.replace(text, |_| "\n\n".to_owned());
    let text = with_bullets(strip(&text));
    let text = with_tables(&near.other(REALIGN), &text).await?;
    Ok(plain_text(&text))
}

fn units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// Text, code, text, and so on.
fn parts(source: &str) -> Vec<&str> {
    let (mut parts, mut last) = (Vec::new(), 0);
    for found in FENCED.all(source) {
        let place = place(&found);
        parts.extend([&source[last..place.start], &source[place.clone()]]);
        last = place.end;
    }
    parts.push(&source[last..]);
    parts
}

/// Signal shows `- item` as it is, so the sign becomes a real one. A line of code can look like a list, and it stays.
fn with_bullets(source: &str) -> String {
    let bullet = |found: &Captures<'_>| format!("{}• ", group(found, 1).unwrap_or_default());
    let parts = parts(source).into_iter().enumerate();
    let parts = parts.map(|(index, part)| {
        if index % 2 == 0 {
            BULLET.replace(part, bullet)
        } else {
            part.to_owned()
        }
    });
    parts.collect()
}

/// Each table becomes a block of code with straight columns.
async fn with_tables(near: &Live<'_>, source: &str) -> Step<String> {
    if !source.contains('|') {
        return Ok(source.to_owned());
    }
    let mut result = String::with_capacity(source.len());
    for (index, part) in parts(source).into_iter().enumerate() {
        if index % 2 == 0 {
            result += &tables_of(near, part).await?;
        } else {
            result += part;
        }
    }
    Ok(result)
}

async fn tables_of(near: &Live<'_>, text: &str) -> Step<String> {
    if !text.contains('|') {
        return Ok(text.to_owned());
    }
    let lines: Vec<_> = text.split('\n').collect();
    let mut result = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        // A table has a line with names, a line with `---`, and all lines with a `|` after it.
        if !lines[at].contains('|') || !is_divider(near, lines.get(at + 1)).await? {
            result.push(lines[at].to_owned());
            at += 1;
            continue;
        }
        let rows = lines[at + 2..].iter();
        let rows = rows
            .take_while(|line| line.contains('|') && !strip(line).is_empty())
            .count();
        let end = at + 2 + rows;
        let table = lines[at..end].join("\n");
        let table: String = near.call("", (table, TABLE_WIDTH)).await?;
        result.extend(["```".to_owned(), table, "```".to_owned()]);
        at = end;
    }
    Ok(result.join("\n"))
}

async fn is_divider(near: &Live<'_>, line: Option<&&str>) -> Step<bool> {
    let Some(line) = line.filter(|line| line.contains('|') && line.contains('-')) else {
        return Ok(false);
    };
    near.function("agent.markdown_tables:is_table_divider", [line])
        .await
}

/// The place of a style: where it begins, its length and its name.
type Style = (usize, usize, &'static str);

/// The letters that went away: where they began and how many they were.
#[derive(Default)]
struct Gone(Vec<(usize, usize)>);

impl Gone {
    /// The new place of a letter.
    fn after(&self, at: usize) -> usize {
        let before = self.0.iter().take_while(|(start, _)| *start < at);
        let gone: usize = before.map(|(start, size)| (*size).min(at - start)).sum();
        at.saturating_sub(gone)
    }

    /// The new place of a style, or `None` when nothing of it is left.
    fn moved(&self, (start, size, name): Style) -> Option<Style> {
        let (from, to) = (self.after(start), self.after(start + size));
        (to > from).then(|| (from, to - from, name))
    }
}

/// The letters between two places. A strange text can have them in the wrong order, and Python gives nothing then.
fn between(text: &str, from: usize, to: usize) -> &str {
    text.get(from..to).unwrap_or_default()
}

/// The plain text and its styles as `start:length:STYLE`.
fn plain_text(text: &str) -> (String, Vec<String>) {
    let (text, blocks) = without_fences(text);
    let (text, blocks, headings) = without_headings(text, blocks);
    let found = marks(&text, &blocks);
    let mut gone = Gone::default();
    let (mut result, mut last) = (String::with_capacity(text.len()), 0);
    let mut inline = Vec::new();
    for (whole, inner, style) in found {
        gone.0.push((whole.start, inner.start - whole.start));
        gone.0.push((inner.end, whole.end - inner.end));
        result += between(&text, last, whole.start);
        inline.push((result.len(), inner.len(), style));
        result += &text[inner];
        last = whole.end;
    }
    result += between(&text, last, text.len());
    let code = blocks
        .into_iter()
        .map(|block| (block.start, block.len(), CODE));
    let mut styles: Vec<_> = code
        .chain(headings)
        .filter_map(|style| gone.moved(style))
        .chain(inline)
        .collect();
    styles.sort_unstable();
    let as_text = |(start, size, name): Style| {
        let (before, inside) = (result.get(..start)?, result.get(start..start + size)?);
        Some(format!("{}:{}:{name}", units(before), units(inside)))
    };
    let styles = styles.into_iter().filter_map(as_text).collect();
    (result, styles)
}

/// The text without the signs around the code, and the places of the code.
fn without_fences(text: &str) -> (String, Vec<Range<usize>>) {
    let (mut result, mut last) = (String::with_capacity(text.len()), 0);
    let mut blocks = Vec::new();
    for found in BLOCK.all(text) {
        let place = place(&found);
        let inner = group(&found, 2).unwrap_or_default().trim_end_matches('\n');
        result += &text[last..place.start];
        blocks.push(result.len()..result.len() + inner.len());
        result += inner;
        last = place.end;
    }
    (result + &text[last..], blocks)
}

/// The text without the `#` signs, the new places of the code, and the headings, which are bold.
fn without_headings(
    text: String,
    blocks: Vec<Range<usize>>,
) -> (String, Vec<Range<usize>>, Vec<Style>) {
    let (mut result, mut last) = (String::with_capacity(text.len()), 0);
    let (mut gone, mut headings) = (Gone::default(), Vec::new());
    for found in HEADING.all(&text) {
        let place = place(&found);
        if blocks.iter().any(|block| block.contains(&place.start)) {
            continue;
        }
        result += between(&text, last, place.start);
        let end = text[place.end..].find('\n');
        let end = end.map_or(text.len(), |size| place.end + size);
        headings.push((result.len(), end - place.end, BOLD));
        result += &text[place.end..end];
        gone.0.push((place.start, place.len()));
        last = end;
    }
    if headings.is_empty() {
        return (text, blocks, headings);
    }
    result += between(&text, last, text.len());
    let blocks = blocks
        .into_iter()
        .map(|block| gone.after(block.start)..gone.after(block.end))
        .collect();
    (result, blocks, headings)
}

/// The places of a mark with its signs and without them, and its style.
type Mark = (Range<usize>, Range<usize>, &'static str);

/// Finds the marks in the text between the blocks of code. A sign in a block does not open a mark.
fn marks(text: &str, blocks: &[Range<usize>]) -> Vec<Mark> {
    let mut sorted: Vec<_> = blocks
        .iter()
        .map(|block| (block.start, block.end))
        .collect();
    sorted.sort_unstable();
    let ends = iter::once(0).chain(sorted.iter().map(|block| block.1));
    let starts = sorted.iter().map(|block| block.0);
    let gaps: Vec<_> = ends
        .zip(starts.chain(iter::once(text.len())))
        .filter(|(from, to)| from < to)
        .collect();
    let mut marks: Vec<Mark> = Vec::new();
    for (pattern, style) in INLINE.iter() {
        for (from, to) in &gaps {
            let Some(text) = text.get(..*to) else {
                continue;
            };
            for found in pattern.all_from(text, *from) {
                let whole = place(&found);
                let Some(inner) = found.get(1) else {
                    continue;
                };
                let touches =
                    |other: &Range<usize>| whole.start < other.end && whole.end > other.start;
                if !blocks.iter().any(touches) && !marks.iter().any(|mark| touches(&mark.0)) {
                    marks.push((whole.clone(), inner.range(), style));
                }
            }
        }
    }
    marks.sort_unstable_by_key(|mark| mark.0.start);
    marks
}

/// The text with the names of people in the places of the signs that Signal puts there.
pub(super) fn with_names(text: String, mut mentions: Vec<Map<String, Value>>) -> Option<String> {
    if !text.contains('\u{fffc}') {
        return Some(text);
    }
    let number = |mention: &Map<String, Value>, name: &str, usual| {
        let Some(number) = mention.get(name) else {
            return Some(usual);
        };
        usize::try_from(number.as_u64()?).ok()
    };
    let starts: Option<Vec<_>> = mentions
        .iter()
        .map(|mention| number(mention, "start", 0))
        .collect();
    starts?;
    // From the end, so that the places before it stay right.
    mentions.sort_by_key(|mention| std::cmp::Reverse(number(mention, "start", 0)));
    let mut letters: Vec<char> = text.chars().collect();
    for mention in mentions {
        let start = number(&mention, "start", 0)?.min(letters.len());
        let end = start.saturating_add(number(&mention, "length", 1)?);
        let end = end.min(letters.len());
        let names = ["number", "uuid"].map(|name| text_of(mention.get(name)));
        let name = names.into_iter().find(|name| !name.is_empty());
        let name = format!("@{}", name.unwrap_or_else(|| "user".to_owned()));
        letters.splice(start..end, name.chars());
    }
    Some(letters.into_iter().collect())
}

/// The styles in a part of the text, with places in this part.
fn styles_of(styles: &[String], part: Range<i64>) -> Vec<String> {
    let mut found = Vec::new();
    for style in styles {
        let mut words = style.splitn(3, ':');
        let mut number = || integer(words.next()?);
        let (start, size) = (number(), number());
        let (Some(start), Some(size), Some(name)) = (start, size, words.next()) else {
            tracing::debug!(
                "[Signal] Ignoring malformed textStyle range: {}",
                repr(&style.as_str().into())
            );
            continue;
        };
        let (from, to) = (start.max(part.start), (start + size).min(part.end));
        if from < to {
            found.push(format!("{}:{}:{name}", from - part.start, to - from));
        }
    }
    found
}

/// The parts of a text that is too long for one message. The styles are known already, so a style can go over the
/// end of a part.
pub(super) fn split(text: String, styles: Vec<String>, most: i64) -> Vec<Styled> {
    let as_size = |size: usize| i64::try_from(size).unwrap_or(i64::MAX);
    if as_size(units(&text)) <= most {
        return vec![Tuple {
            items: (text, styles),
        }];
    }
    let most = (most - NUMBER_SIZE).max(1);
    let mut parts: Vec<(String, Vec<String>)> = Vec::new();
    let (mut part, mut start, mut end) = (String::new(), 0, 0);
    for letter in text.chars() {
        let size = as_size(letter.len_utf16());
        if !part.is_empty() && end - start + size > most {
            parts.push((std::mem::take(&mut part), styles_of(&styles, start..end)));
            start = end;
        }
        part.push(letter);
        end += size;
    }
    parts.push((part, styles_of(&styles, start..end)));
    let count = parts.len();
    if count > 1 {
        for (index, (text, _)) in parts.iter_mut().enumerate() {
            text.extend([" (", &(index + 1).to_string(), "/", &count.to_string(), ")"]);
        }
    }
    parts.into_iter().map(|items| Tuple { items }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(text: &str) -> (String, Vec<String>) {
        plain_text(&with_bullets(text))
    }

    /// The results come from `markdown_to_signal` of Hermes.
    #[test]
    fn the_styles_count_in_units_of_utf_16() {
        let (text, styles) = converted("😀 **fett** und `x`");
        assert_eq!(text, "😀 fett und x");
        assert_eq!(styles, ["3:4:BOLD", "12:1:MONOSPACE"]);
    }

    #[test]
    fn a_heading_is_bold_and_code_stays() {
        let (text, styles) = converted("# Titel\n```sh\n# no *title*\n```\n- a");
        assert_eq!(text, "Titel\n# no *title*\n• a");
        assert_eq!(styles, ["0:5:BOLD", "6:12:MONOSPACE"]);
    }

    #[test]
    fn a_style_can_go_over_the_end_of_a_part() {
        let parts = split("abcdefghijklmno".into(), vec!["3:6:BOLD".into()], 14);
        let parts: Vec<_> = parts.into_iter().map(|part| part.items).collect();
        assert_eq!(parts[0].0, "abcd (1/4)");
        assert_eq!(parts[0].1, ["3:1:BOLD"]);
        assert_eq!(parts[2], ("ijkl (3/4)".into(), vec!["0:1:BOLD".into()]));
    }
}
