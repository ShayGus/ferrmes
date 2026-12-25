use super::{first_characters, table};
use crate::python::{is_whitespace, lines, strip, strip_start};

/// How a chat app measures a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextUnit {
    Character,
    /// A character such as an emoji counts as two.
    Utf16,
}

impl TextUnit {
    pub(super) fn length(self, text: &str) -> usize {
        match self {
            Self::Character => text.chars().count(),
            Self::Utf16 => text.encode_utf16().count(),
        }
    }

    /// The number of characters at the start of the text that fit.
    fn characters_that_fit(self, text: &str, most: usize) -> usize {
        match self {
            Self::Character => most,
            Self::Utf16 => {
                let mut length = 0;
                text.chars()
                    .take_while(|ch| {
                        length += ch.len_utf16();
                        length <= most
                    })
                    .count()
            }
        }
    }
}

/// The room for ` (12/34)` at the end of each part.
const NUMBER: usize = 12;
const FENCE_END: &str = "\n```";

/// What the next part must repeat, because the cut is inside of it.
enum Open {
    Nothing,
    /// Code between two lines with three back quotes. The text is the language.
    Fence(String),
    /// A table. The text is its header.
    Table(String),
}

impl Open {
    fn start_of_part(&self) -> String {
        match self {
            Self::Nothing => String::new(),
            Self::Fence(language) => format!("```{language}\n"),
            Self::Table(header) => format!("{header}\n"),
        }
    }

    fn fence(&self) -> Option<&str> {
        match self {
            Self::Fence(language) => Some(language),
            Self::Nothing | Self::Table(_) => None,
        }
    }
}

/// Splits a text into parts that the chat app can take, and numbers them: `(1/3)`.
///
/// Code, tables and links stay readable in each part. A cut inside of code closes the code, and the next part opens
/// it again. A table goes to the next part as a whole, or the next part repeats its header.
#[must_use]
pub fn split(text: &str, most: usize, unit: TextUnit) -> Vec<String> {
    if unit.length(text) <= most {
        return vec![text.to_owned()];
    }
    let mut parts = Vec::new();
    let mut rest = text;
    let mut open = Open::Nothing;
    // If the rest starts in the middle of a line.
    let mut is_in_line = false;
    while !rest.is_empty() {
        let start = open.start_of_part();
        let used = unit.length(&start) + NUMBER;
        if used + unit.length(rest) <= most {
            let is_open = open
                .fence()
                .is_some_and(|language| fence_after(rest, Some(language)).is_some());
            parts.push(start + rest + if is_open { FENCE_END } else { "" });
            break;
        }
        let room = most
            .checked_sub(used + unit.length(FENCE_END))
            .filter(|room| *room > 0)
            // A limit that is too small for this must not stop the work.
            .unwrap_or_else(|| (most / 2).max(1));
        let cut = find_cut(rest, unit.characters_that_fit(rest, room));
        let cut = around_table(rest, cut, &open, &start, |table| {
            unit.length(table) + NUMBER <= most
        });

        let (body, tail) = rest.split_at(cut);
        rest = strip_start(tail);
        let part = start + body;
        let removed = &tail[..tail.len() - rest.len()];
        let line_ends = removed.matches('\n').count() + usize::from(body.ends_with('\n'));
        open = if let Some(language) = fence_after(body, open.fence()) {
            parts.push(part + FENCE_END);
            Open::Fence(language)
        } else {
            // An empty line ends a table.
            let header = (line_ends <= 1)
                .then(|| next_header(body, &part, is_in_line, open, rest, most / 4, unit))
                .flatten();
            parts.push(part);
            header.map_or(Open::Nothing, Open::Table)
        };
        is_in_line = line_ends == 0;
    }
    let count = parts.len();
    if count == 1 {
        return parts;
    }
    parts
        .iter()
        .zip(1..)
        .map(|(part, number)| format!("{part} ({number}/{count})"))
        .collect()
}

/// Finds a good place for the cut: the end of a line, else a space, but not inside of `code` or of a link.
fn find_cut(text: &str, most: usize) -> usize {
    let head = first_characters(text, most);
    let characters = |end: usize| text[..end].chars().count();
    let mut cut = head
        .rfind('\n')
        .filter(|&end| characters(end) >= most / 2)
        .or_else(|| head.rfind(' '))
        .filter(|&end| end > 0)
        .unwrap_or_else(|| first_characters(text, most.max(1)).len());
    // Each move can cut into another link or code, so look again.
    while let Some(better) = [open_code(&text[..cut]), open_link(&text[..cut])]
        .into_iter()
        .flatten()
        .filter_map(|start| text[..start].rfind([' ', '\n']))
        .rfind(|&end| characters(end) > most / 4)
    {
        cut = better;
    }
    cut
}

/// The place of the back quote that opens `code` which has no end.
fn open_code(text: &str) -> Option<usize> {
    let quotes = text.matches('`').count() - text.matches(r"\`").count();
    if quotes.is_multiple_of(2) {
        return None;
    }
    text.rmatch_indices('`')
        .map(|(start, _)| start)
        .find(|&start| !text[..start].ends_with('\\'))
        .filter(|&start| start > 0)
}

/// The place of the bracket that opens a link which has no end.
fn open_link(text: &str) -> Option<usize> {
    let mut open = None;
    let mut is_in_address = false;
    let mut chars = text.char_indices().peekable();
    while let Some((place, ch)) = chars.next() {
        match ch {
            // The next character is only a letter.
            '\\' => {
                chars.next();
            }
            ')' if is_in_address => {
                is_in_address = false;
                open = None;
            }
            _ if is_in_address => {}
            '[' => open = open.or(Some(place)),
            ']' => {
                is_in_address = open.is_some() && chars.next_if(|(_, next)| *next == '(').is_some();
                if !is_in_address {
                    open = None;
                }
            }
            _ => {}
        }
    }
    open.filter(|&start| start > 0)
}

/// Moves a cut out of a table. Lines inside of code are not a table.
fn around_table(
    text: &str,
    cut: usize,
    open: &Open,
    start_of_part: &str,
    fits: impl Fn(&str) -> bool,
) -> usize {
    if fence_after(&text[..cut], open.fence()).is_some() {
        return cut;
    }
    let cut = if let Open::Table(_) = open {
        // The header of the table is not in the text any more.
        let whole = format!("{start_of_part}{text}");
        table::before_row(&whole, start_of_part.len() + cut)
            .checked_sub(start_of_part.len())
            .filter(|&start| start > 0)
            .unwrap_or(cut)
    } else {
        table::before_row(text, cut)
    };
    table::before_table(text, cut, fits)
}

/// The header that the next part repeats. The end of a line that was cut is not a header.
fn next_header(
    body: &str,
    part: &str,
    is_in_line: bool,
    open: Open,
    rest: &str,
    most: usize,
    unit: TextUnit,
) -> Option<String> {
    if !is_in_line {
        return table::header_to_repeat(part, rest, most, unit);
    }
    let whole_lines = body.split_once('\n').map_or("", |(_, lines)| lines);
    if let Open::Table(header) = open
        && rest.split('\n').next().is_some_and(table::is_row)
        && lines(whole_lines).all(table::is_row)
    {
        return Some(header);
    }
    table::header_to_repeat(whole_lines, rest, most, unit)
}

/// The language of the code that is still open at the end of the text.
fn fence_after(text: &str, open: Option<&str>) -> Option<String> {
    text.split('\n')
        .filter_map(|line| strip(line).strip_prefix("```"))
        .fold(open.map(str::to_owned), |open, tag| match open {
            Some(_) => None,
            None => Some(
                tag.split(is_whitespace)
                    .find(|word| !word.is_empty())
                    .unwrap_or_default()
                    .to_owned(),
            ),
        })
}
