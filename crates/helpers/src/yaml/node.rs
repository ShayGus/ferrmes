//! The tree of a document, before its texts become values.

use std::{collections::HashMap, rc::Rc};

use libyaml_safer::{Event, EventData, Mark, Parser};

use super::{YamlError, scalar};

#[derive(Debug)]
pub(super) struct Node {
    pub tag: String,
    pub at: Mark,
    pub content: Content,
}

#[derive(Debug)]
pub(super) enum Content {
    Text(String),
    List(Vec<Rc<Node>>),
    Map(Vec<(Rc<Node>, Rc<Node>)>),
}

impl Node {
    /// The name of its kind in an error.
    pub fn kind(&self) -> &'static str {
        match self.content {
            Content::Text(_) => "scalar",
            Content::List(_) => "sequence",
            Content::Map(_) => "mapping",
        }
    }
}

pub(super) const PREFIX: &str = "tag:yaml.org,2002:";
const COMPOSER: &str = "ruamel.yaml.composer:ComposerError";

/// The only document of a text. An empty text has none.
pub(super) fn compose(source: &str) -> Result<Option<Rc<Node>>, YamlError> {
    let mut bytes = source.as_bytes();
    let mut parser = Parser::new();
    parser.set_input_string(&mut bytes);
    let mut composer = Composer {
        source,
        parser,
        anchors: HashMap::new(),
    };
    composer.next()?;
    if matches!(composer.next()?.data, EventData::StreamEnd) {
        return Ok(None);
    }
    let first = composer.next()?;
    let root = composer.node(first)?;
    composer.next()?;
    let after = composer.next()?;
    if matches!(after.data, EventData::StreamEnd) {
        return Ok(Some(root));
    }
    let context = ("expected a single document in the stream", root.at);
    let problem = "but found another document".to_owned();
    Err(YamlError::inside(
        COMPOSER,
        source,
        context,
        problem,
        after.start_mark,
    ))
}

struct Composer<'a, 'b> {
    source: &'a str,
    parser: Parser<&'b mut &'a [u8]>,
    /// `None` is a thing that is not complete yet.
    anchors: HashMap<String, Option<Rc<Node>>>,
}

impl Composer<'_, '_> {
    fn next(&mut self) -> Result<Event, YamlError> {
        self.parser
            .parse()
            .map_err(|error| YamlError::of_library(self.source, &error))
    }

    fn node(&mut self, event: Event) -> Result<Rc<Node>, YamlError> {
        let at = event.start_mark;
        let (anchor, tag, content) = match event.data {
            EventData::Alias { anchor } => {
                let known = self.anchors.get(&anchor).cloned().flatten();
                let problem = format!("found undefined alias '{anchor}'");
                return known.ok_or_else(|| YamlError::at(COMPOSER, self.source, problem, at));
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                ..
            } => {
                let tag = match tag.filter(|tag| tag != "!") {
                    Some(tag) => tag,
                    None if plain_implicit => format!("{PREFIX}{}", scalar::kind(&value)),
                    None => format!("{PREFIX}str"),
                };
                (anchor, tag, Content::Text(value))
            }
            EventData::SequenceStart { anchor, tag, .. } => {
                self.begin(anchor.as_ref());
                let mut items = Vec::new();
                loop {
                    let event = self.next()?;
                    if matches!(event.data, EventData::SequenceEnd) {
                        break;
                    }
                    items.push(self.node(event)?);
                }
                (anchor, known(tag, "seq"), Content::List(items))
            }
            EventData::MappingStart { anchor, tag, .. } => {
                self.begin(anchor.as_ref());
                let mut pairs = Vec::new();
                loop {
                    let event = self.next()?;
                    if matches!(event.data, EventData::MappingEnd) {
                        break;
                    }
                    let key = self.node(event)?;
                    let event = self.next()?;
                    pairs.push((key, self.node(event)?));
                }
                (anchor, known(tag, "map"), Content::Map(pairs))
            }
            _ => return Err(YamlError::value("this is no node")),
        };
        let node = Rc::new(Node { tag, at, content });
        if let Some(anchor) = anchor {
            self.anchors.insert(anchor, Some(Rc::clone(&node)));
        }
        Ok(node)
    }

    fn begin(&mut self, anchor: Option<&String>) {
        if let Some(anchor) = anchor {
            self.anchors.insert(anchor.clone(), None);
        }
    }
}

fn known(tag: Option<String>, kind: &str) -> String {
    tag.filter(|tag| tag != "!")
        .unwrap_or_else(|| format!("{PREFIX}{kind}"))
}
