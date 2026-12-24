//! `safe_load`.

use std::{collections::HashSet, rc::Rc};

use base64::{Engine, prelude::BASE64_STANDARD};
use ferrmes_base::python::equal;
use ferrmes_commands::commands::loose::to_text;
use libyaml_safer::Mark;
use serde_json::{Map, Value, json};

use super::{
    YamlError,
    node::{Content, Node, PREFIX, compose},
    scalar,
};

/// More things than this in one document can only be a trap: a list of lists that all are the same one.
const MOST: usize = 5_000_000;

/// The value of a text, in the form of the wire.
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub value: Value,
    /// Whether it has a day without a time, as `{"$day": [2026, 1, 31]}`.
    pub has_day: bool,
}

/// The value of the only document in the text.
pub fn read(source: &str) -> Result<Document, YamlError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let is_wrong = |letter: &char| match *letter {
        '\t' | '\n' | '\r' | '\u{85}' | ' '..='~' => false,
        '\u{a0}'..='\u{fffd}' | '\u{10000}'.. => false,
        _ => true,
    };
    if let Some((index, letter)) = source.chars().enumerate().find(|(_, it)| is_wrong(it)) {
        return Err(YamlError::letter(letter, index));
    }
    let Some(root) = compose(source)? else {
        return Ok(Document::default());
    };
    let mut reader = Reader {
        source,
        count: 0,
        has_day: false,
    };
    let value = reader.value(&root)?;
    Ok(Document {
        value,
        has_day: reader.has_day,
    })
}

type Pairs = Vec<(Rc<Node>, Rc<Node>)>;

struct Reader<'a> {
    source: &'a str,
    count: usize,
    has_day: bool,
}

impl Reader<'_> {
    fn value(&mut self, node: &Node) -> Result<Value, YamlError> {
        self.count += 1;
        if self.count > MOST {
            return Err(YamlError::value("the document is too large"));
        }
        let Some(kind) = node.tag.strip_prefix(PREFIX) else {
            return Err(self.unknown(node));
        };
        match (kind, &node.content) {
            ("null", Content::Text(_)) => Ok(Value::Null),
            ("bool", Content::Text(text)) => scalar::truth(text)
                .map(Value::Bool)
                .ok_or_else(|| YamlError::value(&format!("'{}'", text.to_lowercase()))),
            ("int", Content::Text(text)) => scalar::whole(text),
            ("float", Content::Text(text)) => scalar::float(text),
            ("binary", Content::Text(text)) => self.binary(text, node.at),
            ("timestamp", Content::Text(text)) => self.time(text, node.at),
            ("str", Content::Text(text)) => Ok(text.as_str().into()),
            // A mapping can give the text of a scalar in the key `=`.
            ("str", Content::Map(pairs)) => self.text_of(node, pairs),
            ("seq", Content::List(items)) => items.iter().map(|item| self.value(item)).collect(),
            ("map", Content::Map(_)) => self.map(node),
            ("set", Content::Map(_)) => {
                let pairs = self.pairs(node)?;
                let keys: Vec<_> = pairs.into_iter().map(|(key, _)| key).collect();
                Ok(json!({"$set": keys, "frozen": false}))
            }
            ("omap" | "pairs", Content::List(items)) => self.ordered(kind, node, items),
            ("null" | "bool" | "int" | "float" | "binary" | "str", _) => {
                Err(self.expected("scalar", node))
            }
            ("timestamp", _) => {
                let problem = "failed to construct timestamp from \"\"".to_owned();
                Err(YamlError::constructor(self.source, problem, node.at))
            }
            ("seq", _) => Err(self.expected("sequence", node)),
            ("map" | "set", _) => Err(self.expected("mapping", node)),
            _ => Err(self.unknown(node)),
        }
    }

    fn expected(&self, kind: &str, node: &Node) -> YamlError {
        let problem = format!("expected a {kind} node, but found {}", node.kind());
        YamlError::constructor(self.source, problem, node.at)
    }

    fn unknown(&self, node: &Node) -> YamlError {
        let problem = format!(
            "could not determine a constructor for the tag '{}'",
            node.tag
        );
        YamlError::constructor(self.source, problem, node.at)
    }

    fn binary(&self, text: &str, at: Mark) -> Result<Value, YamlError> {
        let text: String = text.split_whitespace().collect();
        let bytes = BASE64_STANDARD.decode(text).map_err(|error| {
            let problem = format!("failed to decode base64 data: {error}");
            YamlError::constructor(self.source, problem, at)
        })?;
        Ok(json!({"$bytes": BASE64_STANDARD.encode(bytes)}))
    }

    fn time(&mut self, text: &str, at: Mark) -> Result<Value, YamlError> {
        let value = scalar::time(text).unwrap_or_else(|| {
            let problem = format!("failed to construct timestamp from \"{text}\"");
            Err(YamlError::constructor(self.source, problem, at))
        })?;
        self.has_day |= value.get(scalar::DAY).is_some();
        Ok(value)
    }

    fn text_of(&mut self, node: &Node, pairs: &Pairs) -> Result<Value, YamlError> {
        let value = pairs
            .iter()
            .find(|(key, _)| key.tag == format!("{PREFIX}value"));
        match value {
            Some((_, value)) => self.value(value),
            None => Err(self.expected("scalar", node)),
        }
    }

    fn map(&mut self, node: &Node) -> Result<Value, YamlError> {
        let pairs = self.pairs(node)?;
        Ok(dictionary(pairs))
    }

    /// The pairs of a mapping, with those that `<<` takes from other ones.
    fn pairs(&mut self, node: &Node) -> Result<Vec<(Value, Value)>, YamlError> {
        let (merged, own) = self.flat(node)?;
        if merged.is_empty() {
            let mut known = Keys::default();
            let mut pairs: Vec<(Value, Value)> = Vec::with_capacity(own.len());
            for (key_node, value_node) in &own {
                let key = self.key(node, key_node)?;
                let value = self.value(value_node)?;
                if let Some(index) = known.find(&key, &pairs) {
                    let problem = format!(
                        "found duplicate key \"{}\" with value \"{}\" (original value: \"{}\")",
                        to_text(&key),
                        to_text(&value),
                        to_text(&pairs[index].1)
                    );
                    return Err(YamlError::duplicate(
                        self.source,
                        node.at,
                        problem,
                        key_node.at,
                    ));
                }
                known.add(&key);
                pairs.push((key, value));
            }
            return Ok(pairs);
        }
        let mut known = Keys::default();
        let mut pairs: Vec<(Value, Value)> = Vec::new();
        for (key_node, value_node) in merged.iter().chain(&own) {
            let key = self.key(node, key_node)?;
            let value = self.value(value_node)?;
            if let Some(index) = known.find(&key, &pairs) {
                pairs[index].1 = value;
            } else {
                known.add(&key);
                pairs.push((key, value));
            }
        }
        Ok(pairs)
    }

    /// The pairs that `<<` gives, and the own ones.
    fn flat(&self, node: &Node) -> Result<(Pairs, Pairs), YamlError> {
        let Content::Map(pairs) = &node.content else {
            return Err(self.expected("mapping", node));
        };
        let (mut merged, mut own) = (Pairs::new(), Pairs::new());
        for (key, value) in pairs {
            if key.tag != format!("{PREFIX}merge") {
                own.push((Rc::clone(key), Rc::clone(value)));
                continue;
            }
            if !merged.is_empty() {
                let problem = "found duplicate merge key \"<<\"".to_owned();
                return Err(YamlError::duplicate(self.source, node.at, problem, key.at));
            }
            let wrong = |problem: &str, at| YamlError::mapping(self.source, node.at, problem, at);
            match &value.content {
                Content::Map(_) => merged.extend(self.all(value)?),
                Content::List(items) => {
                    for item in items.iter().rev() {
                        if !matches!(item.content, Content::Map(_)) {
                            let problem = format!(
                                "expected a mapping for merging, but found {}",
                                item.kind()
                            );
                            return Err(wrong(&problem, item.at));
                        }
                        merged.extend(self.all(item)?);
                    }
                }
                Content::Text(_) => {
                    let problem =
                        "expected a mapping or list of mappings for merging, but found scalar";
                    return Err(wrong(problem, value.at));
                }
            }
        }
        Ok((merged, own))
    }

    fn all(&self, node: &Node) -> Result<Pairs, YamlError> {
        let (mut pairs, own) = self.flat(node)?;
        pairs.extend(own);
        Ok(pairs)
    }

    fn key(&mut self, map: &Node, node: &Node) -> Result<Value, YamlError> {
        let value = match &node.content {
            // As a key, `=` has no other meaning.
            Content::Text(text) if node.tag == format!("{PREFIX}value") => text.as_str().into(),
            _ => self.value(node)?,
        };
        hashed(value)
            .ok_or_else(|| YamlError::mapping(self.source, map.at, "found unhashable key", node.at))
    }

    fn ordered(&mut self, kind: &str, node: &Node, items: &[Rc<Node>]) -> Result<Value, YamlError> {
        let what = if kind == "omap" {
            "an ordered map"
        } else {
            "pairs"
        };
        let mut pairs = Vec::with_capacity(items.len());
        for item in items {
            let problem = match &item.content {
                Content::Map(pair) if pair.len() == 1 => {
                    pairs.push((self.value(&pair[0].0)?, self.value(&pair[0].1)?));
                    continue;
                }
                Content::Map(pair) => format!(
                    "expected a single mapping item, but found {} items",
                    pair.len()
                ),
                _ => format!("expected a mapping of length 1, but found {}", item.kind()),
            };
            let context = (&*format!("while constructing {what}"), node.at);
            let class = "ruamel.yaml.constructor:ConstructorError";
            return Err(YamlError::inside(
                class,
                self.source,
                context,
                problem,
                item.at,
            ));
        }
        Ok(if kind == "omap" {
            dictionary(pairs)
        } else {
            pairs
                .into_iter()
                .map(|(key, value)| json!({"$tuple": [key, value]}))
                .collect()
        })
    }
}

/// A key as Python has it: a list becomes a tuple. `None` is a value that cannot be a key.
fn hashed(key: Value) -> Option<Value> {
    match key {
        Value::Array(items) => {
            let items: Option<Vec<_>> = items
                .into_iter()
                .map(|item| match item {
                    Value::Array(_) => None,
                    item => hashed(item),
                })
                .collect();
            Some(json!({"$tuple": items?}))
        }
        Value::Object(content)
            if !content.keys().next().is_some_and(|tag| {
                ["$tuple", "$time", "$day", "$int", "$float", "$bytes"].contains(&tag.as_str())
            }) =>
        {
            None
        }
        key => Some(key),
    }
}

/// The keys of a mapping, to find one again. Python takes `1`, `1.0` and `True` for the same key.
#[derive(Default)]
struct Keys {
    texts: HashSet<String>,
    has_other: bool,
}

impl Keys {
    fn add(&mut self, key: &Value) {
        match key.as_str() {
            Some(key) => _ = self.texts.insert(key.to_owned()),
            None => self.has_other = true,
        }
    }

    fn find(&self, key: &Value, pairs: &[(Value, Value)]) -> Option<usize> {
        let is_known = key
            .as_str()
            .map_or(self.has_other, |key| self.texts.contains(key));
        if !is_known {
            return None;
        }
        pairs.iter().position(|(other, _)| equal(other, key))
    }
}

/// A dictionary of Python on the wire.
pub fn dictionary(pairs: Vec<(Value, Value)>) -> Value {
    let is_plain = pairs
        .iter()
        .all(|(key, _)| key.as_str().is_some_and(|key| !key.starts_with('$')));
    if !is_plain {
        let pairs: Vec<_> = pairs
            .into_iter()
            .map(|(key, value)| json!([key, value]))
            .collect();
        return json!({"$map": pairs});
    }
    let pairs = pairs.into_iter().filter_map(|(key, value)| match key {
        Value::String(key) => Some((key, value)),
        _ => None,
    });
    pairs.collect::<Map<_, _>>().into()
}
