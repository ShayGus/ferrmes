//! From the text to nodes. An alias is the number of the node that it names, so a node can hold itself.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use granit_parser::{
    ErrorKind, Event, Options, Parser, ScalarStyle, Span, StructureStyle, Tag as WrittenTag,
};

use crate::{
    YamlError,
    scalar::{Rules, Tag, resolve},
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

pub(crate) fn compose(text: &str) -> Result<Document, YamlError> {
    if text.contains(is_forbidden) {
        return Err(YamlError::Character);
    }
    // The parser wants a space before a comment, and Hermes does not need one after quotes, `]` or `}`.
    let mut text = Cow::Borrowed(text);
    loop {
        match compose_strict(&text) {
            Err(YamlError::Syntax(error)) if *error.kind() == ErrorKind::CommentNotSeparated => {
                let place = error.marker().byte_offset();
                let is_hash =
                    |place: &usize| text.get(*place..).is_some_and(|rest| rest.starts_with('#'));
                let Some(place) = place.filter(is_hash) else {
                    return Err(error.into());
                };
                text.to_mut().insert(place, ' ');
            }
            result => return result,
        }
    }
}

fn compose_strict(text: &str) -> Result<Document, YamlError> {
    let mut composer = Composer {
        text,
        ..Composer::default()
    };
    let mut options = Options::default();
    // Without these two, the parser follows the specification and not `ruamel.yaml`.
    options.bom_inside_document_as_content = true;
    options.block_scalar_eof_without_line_feed = true;
    options.emit_anchor_events = true;
    for event in Parser::new_from_str_with_options(text, options) {
        let (event, span) = event?;
        composer.take(event, span)?;
    }
    Ok(composer.finish())
}

/// Hermes reads a text with `libyaml` and the rules of YAML 1.1. If `libyaml` refuses the text, Hermes reads it again
/// with a parser in Python. After a `---`, that parser takes the rules of YAML 1.2, unless `%YAML 1.1` stands before
/// it. So the list `[http://localhost]` changes the other values of a file that starts with `---`.
#[derive(Default)]
struct Composer<'a> {
    text: &'a str,
    nodes: Vec<Node>,
    anchors: HashMap<usize, NodeId>,
    anchor_names: HashSet<String>,
    open: Vec<Open>,
    /// The scalars without a tag. Their rules are known only at the end of the text.
    untagged: Vec<NodeId>,
    /// A `!` without a text. It is a text for `libyaml` and no value for the parser in Python.
    lone_marks: Vec<NodeId>,
    has_document: bool,
    can_be_newer: bool,
    libyaml_refuses: bool,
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

impl Composer<'_> {
    fn take(&mut self, event: Event<'_>, span: Span) -> Result<(), YamlError> {
        // This event comes after the node that has the anchor, so its place is before the last end.
        if let Event::Anchor { name, .. } = event {
            self.libyaml_refuses |= !self.anchor_names.insert(name.into_owned());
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
            } => {
                if let ScalarStyle::Plain { implicit, .. } = style {
                    let is_empty = implicit && anchor_id == 0 && tag.is_none();
                    self.check_plain(&value, is_empty, marks, line)?;
                }
                let tag = match tag.as_deref() {
                    None if !matches!(style, ScalarStyle::Plain { .. }) => Tag::Str,
                    Some(tag) if !is_non_specific(tag) => Tag::from_written(tag),
                    // Hermes also takes a text in quotes for a number if `!` stands before it.
                    mark => {
                        if mark.is_some()
                            && matches!(style, ScalarStyle::Plain { implicit: true, .. })
                        {
                            self.lone_marks.push(self.nodes.len());
                        }
                        self.untagged.push(self.nodes.len());
                        Tag::Str
                    }
                };
                self.push(Kind::Scalar(value.into_owned()), tag, anchor_id, line);
            }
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
        self.can_be_newer = is_explicit && version != Some((1, 1));
        Ok(())
    }

    /// Finds what the parser accepts and `libyaml` refuses, and gives an error if the parser in Python does it too.
    fn check_plain(
        &mut self,
        text: &str,
        is_empty: bool,
        marks: &str,
        line: usize,
    ) -> Result<(), YamlError> {
        let Some(parent) = self.open.last() else {
            return Ok(());
        };
        let is_key = parent.key.is_none() && matches!(self.nodes[parent.id].kind, Kind::Map(_));
        let has_no_key = is_empty && is_key && !has_question_mark(marks);
        // In YAML 1.1, a `?` ends a text in brackets or braces, and a `:` cannot start one.
        let has_mark =
            parent.is_flow && (text.starts_with(':') || text.chars().skip(1).any(|ch| ch == '?'));
        if has_no_key && parent.is_pair || !self.can_be_newer && (has_no_key || has_mark) {
            let problem = "expected a key or a value";
            return Err(YamlError::Parser { problem, line });
        }
        let is_explicit_pair = parent.is_pair && is_key && is_empty && has_question_mark(marks);
        self.libyaml_refuses |=
            has_no_key || is_explicit_pair || parent.is_flow && text.contains([':', '?']);
        Ok(())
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

    fn finish(mut self) -> Document {
        let rules = if self.can_be_newer && self.libyaml_refuses {
            Rules::Yaml12
        } else {
            Rules::Yaml11
        };
        for id in self.untagged {
            let node = &mut self.nodes[id];
            if let Kind::Scalar(text) = &node.kind {
                node.tag = resolve(text, rules);
            }
        }
        if !self.libyaml_refuses {
            for id in self.lone_marks {
                self.nodes[id].tag = Tag::Str;
            }
        }
        Document {
            nodes: self.nodes,
            rules,
        }
    }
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
