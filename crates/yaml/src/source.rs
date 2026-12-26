//! The text for `granit-parser`. That parser ends a line only at a line feed or a carriage return. Hermes also ends one
//! at U+0085, U+2028 and U+2029, and keeps the last two in a value.

use std::{borrow::Cow, ops::Range};

use granit_parser::{Event, Options, Parser, ScalarStyle};

use crate::YamlError;

const RARE_BREAKS: [char; 3] = ['\u{85}', '\u{2028}', '\u{2029}'];
/// The line ends in a value. U+0085 is a line feed there.
const BLOCK_BREAKS: [char; 3] = ['\n', '\u{2028}', '\u{2029}'];

pub(crate) fn options() -> Options {
    let mut options = Options::default();
    // Without these two, the parser follows the specification and not `ruamel.yaml`.
    options.bom_inside_document_as_content = true;
    options.block_scalar_eof_without_line_feed = true;
    options.emit_anchor_events = true;
    options
}

#[derive(Clone)]
pub(crate) struct Source<'a> {
    text: Cow<'a, str>,
    /// Where a line feed took the place of a rare line end, and what a value gets there.
    breaks: Vec<(usize, char)>,
    /// This character takes the place of a `:` that the parser must not see. The text does not have it.
    colon: char,
}

impl<'a> Source<'a> {
    /// `None` means that the text has each of the 6400 characters that can take the place of a `:`.
    pub(crate) fn new(text: &'a str) -> Option<Self> {
        let colon = ('\u{e000}'..='\u{f8ff}').find(|ch| !text.contains(*ch))?;
        if !text.contains(RARE_BREAKS) && !text.contains('\r') {
            return Some(Self {
                text: text.into(),
                breaks: Vec::new(),
                colon,
            });
        }
        let mut written = String::with_capacity(text.len());
        let mut breaks = Vec::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\u{85}' => breaks.push((written.len(), '\n')),
                '\u{2028}' | '\u{2029}' => breaks.push((written.len(), ch)),
                // A carriage return and the line feed of a rare line end would count as one. And only `\n` ends a line
                // for the code that looks into the text.
                '\r' => {
                    chars.next_if_eq(&'\n');
                }
                _ => {
                    written.push(ch);
                    continue;
                }
            }
            written.push('\n');
        }
        Some(Self {
            text: written.into(),
            breaks,
            colon,
        })
    }

    /// The parser in Python does not start a new column after a rare line end, so the next line never ends a text there.
    /// Blanks at the start of that line do the same.
    pub(crate) fn keep_columns(&mut self) {
        for index in 0..self.breaks.len() {
            let at = self.breaks[index].0;
            let line_start = self.text[..at].rfind('\n').map_or(0, |end| end + 1);
            let column = self.text[line_start..=at].chars().count();
            self.text.to_mut().insert_str(at + 1, &" ".repeat(column));
            for (later, _) in &mut self.breaks[index + 1..] {
                *later += column;
            }
        }
    }

    /// Whether a line after a rare line end looks like the start or the end of a document.
    pub(crate) fn has_document_mark(&self) -> bool {
        self.breaks.iter().any(|(at, _)| {
            let line = &self.text[at + 1..];
            let mark = line.strip_prefix("---").or(line.strip_prefix("..."));
            mark.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\n']))
        })
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn insert_space(&mut self, place: usize) {
        self.text.to_mut().insert(place, ' ');
        for (at, _) in &mut self.breaks {
            *at += usize::from(*at >= place);
        }
    }

    /// Makes the `:` at this place a part of the text before it.
    pub(crate) fn hide_colon(&mut self, place: usize) {
        let colon = self.colon.to_string();
        self.text.to_mut().replace_range(place..=place, &colon);
        for (at, _) in &mut self.breaks {
            if *at > place {
                *at += colon.len() - 1;
            }
        }
    }

    pub(crate) fn show_colons(&self, value: &str) -> Option<String> {
        value
            .contains(self.colon)
            .then(|| value.replace(self.colon, ":"))
    }

    pub(crate) fn rare_breaks(&self) -> usize {
        self.breaks.len()
    }

    pub(crate) fn rare_breaks_in(&self, span: Range<usize>) -> usize {
        self.breaks_in(span).len()
    }

    fn breaks_in(&self, span: Range<usize>) -> &[(usize, char)] {
        let start = self.breaks.partition_point(|(at, _)| *at < span.start);
        let end = self.breaks.partition_point(|(at, _)| *at < span.end);
        self.breaks.get(start..end).unwrap_or_default()
    }

    /// What Hermes puts into a value for the line feed at this place.
    fn break_at(&self, place: usize) -> char {
        self.breaks
            .binary_search_by_key(&place, |(at, _)| *at)
            .map_or('\n', |found| self.breaks[found].1)
    }

    /// The value of a text with U+2028 or U+2029 as a line end. For another text, the value of the parser is right.
    pub(crate) fn folded(
        &self,
        value: &str,
        style: ScalarStyle,
        span: Range<usize>,
        indent: usize,
    ) -> Result<Option<String>, YamlError> {
        let is_block = matches!(
            style,
            ScalarStyle::Literal { .. } | ScalarStyle::Folded { .. }
        );
        let start = if is_block {
            self.block_start(value, span.start)
        } else {
            span.start
        };
        let breaks = self.breaks_in(start..span.end);
        if breaks.iter().all(|(_, ch)| *ch == '\n') {
            return Ok(None);
        }
        let raw = &self.text[span.clone()];
        let inner = raw.get(1..raw.len().saturating_sub(1)).unwrap_or_default();
        Ok(Some(match style {
            ScalarStyle::SingleQuoted { .. } => {
                self.joined(inner, span.start + 1, false).replace("''", "'")
            }
            ScalarStyle::DoubleQuoted { .. } => {
                let line = self.joined(inner, span.start + 1, true);
                double_quoted(&format!("\"{line}\""))?
            }
            ScalarStyle::Literal { .. } => self.block(value, span, indent),
            ScalarStyle::Folded { .. } => fold_block(&self.block(value, span, indent)),
            _ => self.joined(raw, span.start, false),
        }))
    }

    /// The lines of a text without a block, as one line. With `has_escapes`, a line feed becomes an escape, and a `\`
    /// before a line end removes it.
    fn joined(&self, raw: &str, start: usize, has_escapes: bool) -> String {
        let mut joined = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(end) = rest.find('\n') {
            joined.push_str(&rest[..end]);
            let blanks = joined.len() - joined.trim_end_matches([' ', '\t']).len();
            let text = joined.len() - blanks;
            let blank = joined[text..].chars().next();
            joined.truncate(text);
            let is_escape = has_escapes && ends_with_escape(&joined);
            if is_escape {
                // The blank after the `\` is a part of the value.
                joined.extend(blank);
            }
            let after = rest[end..].trim_start_matches([' ', '\t', '\n']);
            let gap = raw.len() - rest.len() + end..raw.len() - after.len();
            let mut breaks: Vec<char> = raw[gap.clone()]
                .match_indices('\n')
                .map(|(at, _)| self.break_at(start + gap.start + at))
                .collect();
            if is_escape && blanks == 0 {
                joined.pop();
                breaks.remove(0);
            } else if breaks == ['\n'] {
                breaks[0] = ' ';
            } else if breaks[0] == '\n' {
                breaks.remove(0);
            }
            for ch in breaks {
                match ch {
                    '\n' if has_escapes => joined.push_str("\\n"),
                    _ => joined.push(ch),
                }
            }
            rest = after;
        }
        joined.push_str(rest);
        joined
    }

    /// The place after the first line of a block, which holds the `|` or the `>`. The parser starts a block at its first
    /// text, and only a block without a text at its mark.
    pub(crate) fn block_start(&self, value: &str, start: usize) -> usize {
        let (before, after) = self.text.split_at(start);
        let is_empty = value.trim_matches('\n').is_empty();
        let end = if is_empty && after.starts_with(['|', '>']) {
            start
        } else {
            before.trim_end_matches([' ', '\n']).len()
        };
        self.text[end..]
            .find('\n')
            .map_or(self.text.len(), |line_end| end + line_end + 1)
    }

    /// The value of a block without folding. `value` is what the parser made of it.
    fn block(&self, value: &str, span: Range<usize>, indent: usize) -> String {
        let start = self.block_start(value, span.start);
        let kept = value.len() - value.trim_end_matches('\n').len();
        if kept == value.len() {
            let ends = self.text[start..].match_indices('\n').take(kept);
            return ends.map(|(at, _)| self.break_at(start + at)).collect();
        }
        let mut block = String::with_capacity(span.len());
        let mut place = start;
        for line in self.text[start..span.end].split_inclusive('\n') {
            let blanks = line.len() - line.trim_start_matches(' ').len();
            let text = &line[blanks.min(indent)..];
            place += line.len();
            match text.strip_suffix('\n') {
                Some(text) => {
                    block.push_str(text);
                    block.push(self.break_at(place - 1));
                }
                None => block.push_str(text),
            }
        }
        let text = block.trim_end_matches(BLOCK_BREAKS).len();
        let ends = block[text..].chars().take(kept).map(char::len_utf8);
        let end = text + ends.sum::<usize>();
        block.truncate(end);
        block
    }
}

fn ends_with_escape(text: &str) -> bool {
    (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
}

fn double_quoted(text: &str) -> Result<String, YamlError> {
    for event in Parser::new_from_str_with_options(text, options()) {
        if let (Event::Scalar { value, .. }, _) = event? {
            return Ok(value.into_owned());
        }
    }
    let problem = "found no text";
    Err(YamlError::Parser { problem, line: 1 })
}

/// Folds the lines of a literal block as `libyaml` does. Only a line feed becomes a space.
fn fold_block(literal: &str) -> String {
    let mut folded = String::with_capacity(literal.len());
    let mut rest = literal.trim_start_matches(BLOCK_BREAKS);
    folded.push_str(&literal[..literal.len() - rest.len()]);
    while let Some(end) = rest.find(BLOCK_BREAKS) {
        let (line, after) = rest.split_at(end);
        let next = after.trim_start_matches(BLOCK_BREAKS);
        let breaks = &after[..after.len() - next.len()];
        let is_joined =
            !next.is_empty() && !line.starts_with([' ', '\t']) && !next.starts_with([' ', '\t']);
        folded.push_str(line);
        folded.push_str(match breaks {
            "\n" if is_joined => " ",
            _ if is_joined => breaks.strip_prefix('\n').unwrap_or(breaks),
            _ => breaks,
        });
        rest = next;
    }
    folded.push_str(rest);
    folded
}
