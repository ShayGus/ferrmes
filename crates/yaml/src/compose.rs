//! From the text to nodes. An alias is the number of the node that it names, so a node can hold itself.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use granit_parser::{
    ErrorKind, Event, Parser, ScalarStyle, ScanError, Span, StructureStyle, Tag as WrittenTag,
};

use crate::{
    YamlError,
    scalar::{Rules, Tag, resolve},
    source::{Source, options},
};

pub(crate) type NodeId = usize;

pub(crate) struct Node {
    pub(crate) tag: Tag,
    pub(crate) kind: Kind,
    pub(crate) line: usize,
}

pub(crate) enum Kind {
    Scalar(String),
    List(Vec<NodeId>),
    Map(Vec<(NodeId, NodeId)>),
}

/// The nodes of a text. The first one is the root, if there is one.
pub(crate) struct Document {
    pub(crate) nodes: Vec<Node>,
    pub(crate) rules: Rules,
}

/// The two parsers of Hermes. They end the name of an anchor at different places, for example.
#[derive(Clone, Copy, PartialEq)]
enum Reader {
    Libyaml,
    Python,
}

const UNREADABLE: YamlError = YamlError::Parser {
    problem: "found a text that no reader of Hermes takes",
    line: 1,
};

/// Hermes reads a text with `libyaml` and the rules of YAML 1.1. If `libyaml` refuses the text, Hermes reads it again
/// with a parser in Python. After a `---`, that parser takes the rules of YAML 1.2, unless `%YAML 1.1` stands before
/// it. So the list `[http://localhost]` changes the other values of a file that starts with `---`.
pub(crate) fn compose(text: &str) -> Result<Document, YamlError> {
    if text.contains(is_forbidden) {
        return Err(YamlError::Character);
    }
    let mut source = Source::new(text).ok_or(YamlError::Character)?;
    match compose_as(Reader::Libyaml, source.clone()) {
        Ok(Some(document)) => return Ok(document),
        // `libyaml` reads the text in `[-]`. The parser in Python can find another value in it, so this error stays.
        Err(YamlError::Syntax(error))
            if *error.kind() == ErrorKind::PlainScalarStartsWithDashFlowIndicator =>
        {
            return Err(YamlError::Syntax(error));
        }
        _ => {}
    }
    if source.has_document_mark() {
        let problem = "found a document mark after the character U+0085, U+2028 or U+2029";
        return Err(YamlError::Parser { problem, line: 1 });
    }
    source.keep_columns();
    compose_as(Reader::Python, source)?.ok_or(UNREADABLE)
}

/// `None` means that `libyaml` refuses the text and `granit-parser` does not.
///
/// `granit-parser` wants a space at some places where the parsers of Hermes need none, such as before a comment and
/// after the `?` in `[?x]`. It also takes the `:` in `[x:]` for a mark. Each pass finds one such place. There are fewer
/// of them than characters, so the passes end.
fn compose_as(reader: Reader, mut source: Source<'_>) -> Result<Option<Document>, YamlError> {
    for _ in 0..=source.text().len() {
        let mut composer = Composer::new(reader, &source);
        let result = composer.read();
        let edit = composer.edit.or_else(|| match &result {
            Err(YamlError::Syntax(error)) => composer.space_at_error(error).map(Edit::Space),
            _ => None,
        });
        match edit {
            Some(Edit::Space(place)) => source.insert_space(place),
            Some(Edit::Colon(place)) => source.hide_colon(place),
            None => {
                result?;
                return Ok(composer.finish());
            }
        }
    }
    Err(UNREADABLE)
}

/// What the text needs before `granit-parser` reads it as Hermes does.
#[derive(Clone, Copy)]
enum Edit {
    Space(usize),
    /// The `:` at this place is a part of the text before it.
    Colon(usize),
}

struct Composer<'a> {
    reader: Reader,
    source: &'a Source<'a>,
    text: &'a str,
    rules: Rules,
    nodes: Vec<Node>,
    anchors: HashMap<usize, NodeId>,
    anchor_names: HashSet<String>,
    open: Vec<Open>,
    has_document: bool,
    is_refused: bool,
    /// The first edit that the text needs. What comes after its place can be wrong.
    edit: Option<Edit>,
    /// The line ends of a rare kind that stand in a text on more than one line.
    rare_breaks: usize,
    /// The end of the last event.
    end: usize,
}

/// A collection that did not end yet, with the key that waits for its value.
struct Open {
    id: NodeId,
    key: Option<NodeId>,
    is_flow: bool,
    /// A map without braces in a list, as in `[a: 1]`.
    is_pair: bool,
}

impl<'a> Composer<'a> {
    fn new(reader: Reader, source: &'a Source<'a>) -> Self {
        Self {
            reader,
            source,
            text: source.text(),
            rules: Rules::Yaml11,
            nodes: Vec::new(),
            anchors: HashMap::new(),
            anchor_names: HashSet::new(),
            open: Vec::new(),
            has_document: false,
            is_refused: false,
            edit: None,
            rare_breaks: 0,
            end: 0,
        }
    }

    fn read(&mut self) -> Result<(), YamlError> {
        for event in Parser::new_from_str_with_options(self.text, options()) {
            let (event, span) = event?;
            self.take(event, span)?;
            if self.edit.is_some() {
                break;
            }
        }
        // The parser in Python loses count of its columns at such a line end, and then takes a text for a key.
        if self.reader == Reader::Python && self.rare_breaks < self.source.rare_breaks() {
            let problem = "found the character U+0085, U+2028 or U+2029 between two values";
            return Err(YamlError::Parser { problem, line: 1 });
        }
        Ok(())
    }

    fn space_at_error(&self, error: &ScanError) -> Option<usize> {
        let place = error.marker().byte_offset()?;
        let rest = self.text.get(place..)?;
        match error.kind() {
            ErrorKind::CommentNotSeparated => rest.starts_with('#').then_some(place),
            ErrorKind::UnknownAnchor if self.reader == Reader::Libyaml => {
                let name = rest.strip_prefix('*')?;
                let name = name
                    .split(|ch: char| ch.is_whitespace() || ",[]{}".contains(ch))
                    .next()?;
                let end = place + 1 + name_end(name)?;
                let is_flow = self.open.last().is_some_and(|parent| parent.is_flow);
                // In brackets or braces, the `:` in `*r:x` is a mark and also needs a space after it.
                let is_joined =
                    is_flow && self.text[end..].starts_with(':') && !name.ends_with(':');
                Some(if is_joined { end + 1 } else { end })
            }
            _ => None,
        }
    }

    fn take(&mut self, event: Event<'_>, span: Span) -> Result<(), YamlError> {
        // This event comes after the node that has the anchor, so its place is before the last end.
        if let Event::Anchor { name, .. } = event {
            if self.reader == Reader::Libyaml && !name.chars().all(is_name_char) {
                let start = span.start.byte_offset().unwrap_or(self.end);
                self.edit = name_end(&name).map(|end| Edit::Space(start + 1 + end));
                self.is_refused = true;
            }
            self.is_refused |= !self.anchor_names.insert(name.into_owned());
            return Ok(());
        }
        let line = span.start.line();
        let start = span.start.byte_offset().unwrap_or(self.end);
        let marks = self.text.get(self.end..start).unwrap_or_default();
        self.end = span.end.byte_offset().unwrap_or(start);
        // The parser accepts a `...` before the first document.
        if !self.has_document && has_end_mark(marks) {
            return Err(no_document_start(line));
        }
        match event {
            Event::DocumentStart {
                explicit, version, ..
            } => {
                let version = version.map(|version| (version.major, version.minor));
                self.start_document(explicit, version, line)?;
            }
            Event::SequenceEnd { .. } | Event::MappingEnd { .. } => {
                self.open.pop();
            }
            Event::Alias { anchor_id, .. } => {
                if let Some(node) = self.anchors.get(&anchor_id) {
                    self.add(*node);
                }
            }
            Event::Scalar {
                value,
                style,
                anchor_id,
                tag,
                ..
            } => self.take_scalar(value, style, anchor_id, tag.as_deref(), marks, span)?,
            Event::SequenceStart {
                anchor_id,
                tag,
                style,
                ..
            } => {
                let tag = collection_tag(tag.as_deref(), Tag::Seq);
                let id = self.push(Kind::List(Vec::new()), tag, anchor_id, line);
                self.open.push(Open {
                    id,
                    key: None,
                    is_flow: style == StructureStyle::Flow,
                    is_pair: false,
                });
            }
            Event::MappingStart {
                anchor_id,
                tag,
                style,
                ..
            } => {
                let tag = collection_tag(tag.as_deref(), Tag::Map);
                let id = self.push(Kind::Map(Vec::new()), tag, anchor_id, line);
                let is_flow = style == StructureStyle::Flow;
                let rest = self.text.get(start..).unwrap_or_default();
                self.open.push(Open {
                    id,
                    key: None,
                    is_flow,
                    is_pair: is_flow && !rest.starts_with('{'),
                });
                // In `[? a: 1]`, the start of the map is the `?`.
                self.end = start;
            }
            _ => {}
        }
        Ok(())
    }

    fn take_scalar(
        &mut self,
        value: Cow<'_, str>,
        style: ScalarStyle,
        anchor_id: usize,
        tag: Option<&WrittenTag>,
        marks: &str,
        span: Span,
    ) -> Result<(), YamlError> {
        let line = span.start.line();
        let start = span.start.byte_offset().unwrap_or(self.end);
        let mut shown = None;
        let has_properties = anchor_id != 0 || tag.is_some();
        if let ScalarStyle::Plain { implicit, .. } = style {
            if self.starts_with_mark(&value) {
                self.edit = Some(Edit::Space(start + 1));
                return Ok(());
            }
            if let Some(place) = self.colon_at_end(implicit) {
                self.edit = Some(Edit::Colon(place));
                return Ok(());
            }
            shown = self.source.show_colons(&value);
            self.check_plain(
                shown.as_deref().unwrap_or(&value),
                implicit && !has_properties,
                marks,
                span,
            )?;
        }
        let value = shown.map_or(value, Cow::Owned);
        let is_block = matches!(
            style,
            ScalarStyle::Literal { .. } | ScalarStyle::Folded { .. }
        );
        if is_block && self.open.is_empty() && self.has_mark_in_root(&value, start) {
            let problem = "a text block at the top level has a line that starts with a mark";
            return Err(YamlError::Parser { problem, line });
        }
        self.is_refused |= is_block && self.has_tab_as_indentation(&value, start, marks);
        if !is_block {
            self.rare_breaks += self.source.rare_breaks_in(start..self.end);
        }
        let value = self
            .source
            .folded(&value, style, start..self.end, span.start.col())?
            .map_or(value, Cow::Owned);
        let tag = match tag {
            None if !matches!(style, ScalarStyle::Plain { .. }) => Tag::Str,
            Some(tag) if !is_non_specific(tag) => Tag::from_written(tag),
            // Hermes also takes a text in quotes for a number if `!` stands before it.
            mark => {
                // A `!` without a text is a text for `libyaml` and no value for the parser in Python.
                if mark.is_some()
                    && self.reader == Reader::Libyaml
                    && matches!(style, ScalarStyle::Plain { implicit: true, .. })
                {
                    Tag::Str
                } else {
                    resolve(&value, self.rules)
                }
            }
        };
        self.push(Kind::Scalar(value.into_owned()), tag, anchor_id, line);
        Ok(())
    }

    fn start_document(
        &mut self,
        is_explicit: bool,
        version: Option<(u32, u32)>,
        line: usize,
    ) -> Result<(), YamlError> {
        if self.has_document {
            return Err(if is_explicit {
                YamlError::SecondDocument { line }
            } else {
                no_document_start(line)
            });
        }
        if !matches!(version, None | Some((1, 1 | 2))) {
            let class = "AssertionError";
            return Err(YamlError::Value { class, line });
        }
        self.has_document = true;
        if self.reader == Reader::Python && is_explicit && version != Some((1, 1)) {
            self.rules = Rules::Yaml12;
        }
        Ok(())
    }

    /// In brackets or braces, the parsers of Hermes take a `?` or a `:` for a mark, also when no space comes after it.
    fn starts_with_mark(&self, text: &str) -> bool {
        self.open.last().is_some_and(|parent| parent.is_flow)
            && (text.starts_with('?') || text.starts_with(':') && self.is_colon_a_mark())
    }

    /// Whether Hermes takes a `:` for a mark if it stands at the start of a text in brackets or braces.
    fn is_colon_a_mark(&self) -> bool {
        self.rules == Rules::Yaml11
            || self.open.last().is_some_and(|parent| {
                let is_map = matches!(self.nodes[parent.id].kind, Kind::Map(_));
                is_map && !parent.is_pair
            })
    }

    /// In brackets or braces, Hermes takes the last `:` in `[x:]` and `{x :, y: 1}` for a part of the text.
    fn colon_at_end(&self, is_empty: bool) -> Option<usize> {
        let parent = self.open.last().filter(|parent| parent.is_flow)?;
        if is_empty && (parent.key.is_some() || self.is_colon_a_mark()) {
            return None;
        }
        let rest = self.text[self.end..].trim_start_matches(|ch: char| ch.is_ascii_whitespace());
        rest.strip_prefix(':')?
            .starts_with([',', '[', ']', '{', '}'])
            .then_some(self.text.len() - rest.len())
    }

    /// After a `?` in brackets without a key, `libyaml` skips the next mark. It then wants a `,` or a `]`. This gives the
    /// first character after that mark, or `None` if there is no such mark.
    fn after_empty_key(&self, question_mark: usize) -> Option<char> {
        let rest = self.text[question_mark..].trim_start_matches('?');
        let rest = without_blanks(rest).strip_prefix([':', ','])?;
        without_blanks(rest).chars().next()
    }

    /// Finds what `granit-parser` accepts and Hermes refuses.
    fn check_plain(
        &mut self,
        text: &str,
        is_empty: bool,
        marks: &str,
        span: Span,
    ) -> Result<(), YamlError> {
        let line = span.start.line();
        let Some(parent) = self.open.last() else {
            return Ok(());
        };
        let is_key = parent.key.is_none() && matches!(self.nodes[parent.id].kind, Kind::Map(_));
        let mut is_pair_refused = false;
        let start = span.start.byte_offset().unwrap_or(self.end);
        // The second `:` can have another character in its place.
        let has_two_colons = text.starts_with("::") || self.text[start..].starts_with("::");
        if parent.is_pair && is_key && has_question_mark(marks) && (is_empty || has_two_colons) {
            let next = self.after_empty_key(start - marks.len());
            if next == Some(':') || !is_empty {
                // `libyaml` takes this `:` for the mark of the value. `granit-parser` cannot read it so.
                let problem = "expected a key after a `?`";
                return Err(YamlError::Parser { problem, line });
            }
            is_pair_refused = !matches!(next, Some(',' | ']'));
        }
        let has_no_key = is_empty && is_key && !has_question_mark(marks);
        if self.reader == Reader::Libyaml {
            self.is_refused |=
                has_no_key || is_pair_refused || parent.is_flow && text.contains([':', '?']);
            return Ok(());
        }
        // In YAML 1.1, a `?` ends a text in brackets or braces.
        let has_mark = parent.is_flow && text.contains('?');
        let is_older = self.rules == Rules::Yaml11;
        if has_no_key && parent.is_pair || is_older && (has_no_key || has_mark) {
            let problem = "expected a key or a value";
            return Err(YamlError::Parser { problem, line });
        }
        Ok(())
    }

    /// Hermes takes such a line for a part of the text, for a comment or for the end of the document. A whole file that
    /// is one text holds no settings, so an error is enough.
    fn has_mark_in_root(&self, value: &str, start: usize) -> bool {
        let is_end = |line: &&str| line.starts_with("---") || line.starts_with("...");
        let lines = self.text[self.source.block_start(value, start)..].lines();
        let first = lines
            .clone()
            .find(|line| !line.trim_matches(' ').is_empty());
        first.as_ref().is_some_and(is_end)
            || lines
                .take_while(|line| !is_end(line))
                .any(|line| line.trim_start_matches('\t').starts_with('#'))
    }

    /// `libyaml` refuses a tab in the blanks before a line of a block. The first line of text can start with a tab only
    /// if the line with the `|` or the `>` has a number.
    fn has_tab_as_indentation(&self, value: &str, start: usize, marks: &str) -> bool {
        let header = without_comments(marks).filter(|line| !line.trim().is_empty());
        let header = header.last().unwrap_or_default().trim_end();
        let has_number = header
            .trim_end_matches(['+', '-'])
            .ends_with(|ch: char| ch.is_ascii_digit());
        let block = &self.text[self.source.block_start(value, start)..];
        let is_empty = value.trim_matches('\n').is_empty();
        self.text[self.end..].starts_with('\t')
            || (is_empty || !has_number) && block.trim_start_matches([' ', '\n']).starts_with('\t')
    }

    fn push(&mut self, kind: Kind, tag: Tag, anchor: usize, line: usize) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node { tag, kind, line });
        // The parser gives 0 to a node without an anchor.
        if anchor != 0 {
            self.anchors.insert(anchor, id);
        }
        self.add(id);
        id
    }

    fn add(&mut self, id: NodeId) {
        let Some(parent) = self.open.last_mut() else {
            return;
        };
        match &mut self.nodes[parent.id].kind {
            Kind::List(items) => items.push(id),
            Kind::Map(pairs) => match parent.key.take() {
                Some(key) => pairs.push((key, id)),
                None => parent.key = Some(id),
            },
            Kind::Scalar(_) => {}
        }
    }

    fn finish(self) -> Option<Document> {
        let is_refused = self.is_refused && self.reader == Reader::Libyaml;
        (!is_refused).then_some(Document {
            nodes: self.nodes,
            rules: self.rules,
        })
    }
}

/// `libyaml` takes only these characters for the name of an anchor.
fn is_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')
}

/// The place where the name of an anchor ends for `libyaml`, or `None` if `libyaml` refuses the name.
fn name_end(name: &str) -> Option<usize> {
    let end = name.find(|ch| !is_name_char(ch)).filter(|end| *end > 0)?;
    name[end..]
        .starts_with(['?', ':', '%', '@', '`'])
        .then_some(end)
}

fn no_document_start(line: usize) -> YamlError {
    let problem = "expected the start of a document";
    YamlError::Parser { problem, line }
}

/// Only marks and comments stand between two events, so each `#` starts a comment.
fn without_comments(marks: &str) -> impl Iterator<Item = &str> {
    marks
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
}

/// The text after the blanks and comments at its start.
fn without_blanks(text: &str) -> &str {
    let text = text.trim_start_matches([' ', '\t', '\n']);
    match text.strip_prefix('#') {
        Some(comment) => without_blanks(comment.trim_start_matches(|ch| ch != '\n')),
        None => text,
    }
}

fn has_end_mark(marks: &str) -> bool {
    without_comments(marks).any(|line| line.trim_start_matches('\u{feff}').starts_with("..."))
}

fn has_question_mark(marks: &str) -> bool {
    without_comments(marks).any(|line| line.contains('?'))
}

fn is_non_specific(tag: &WrittenTag) -> bool {
    tag.original() == "!"
}

fn collection_tag(tag: Option<&WrittenTag>, default: Tag) -> Tag {
    match tag {
        Some(tag) if !is_non_specific(tag) => Tag::from_written(tag),
        _ => default,
    }
}

/// `Reader.NON_PRINTABLE` of `ruamel.yaml`.
fn is_forbidden(ch: char) -> bool {
    matches!(ch, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\x7f'..='\u{84}' | '\u{86}'..='\u{9f}' | '\u{fffe}' | '\u{ffff}')
}
