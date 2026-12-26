//! From nodes to values: `construct_mapping` and `flatten_mapping` of `ruamel.yaml`.

use ferrmes_types::float_repr;
use indexmap::{IndexMap, map::Entry};

use crate::{
    Yaml, YamlError,
    compose::{Document, Kind, Node, NodeId},
    scalar::{Tag, value},
};

/// Python shares the value of an anchor, and a copy here takes room at each alias. So a small text could fill the
/// memory. No real file comes near these limits.
const MOST_VALUES: usize = 250_000;
const MOST_LEVELS: usize = 512;

type Pair = (NodeId, NodeId);

pub(crate) fn construct(document: &Document) -> Result<Yaml, YamlError> {
    if document.nodes.is_empty() {
        return Ok(Yaml::Null);
    }
    let mut constructor = Constructor {
        document,
        open: Vec::new(),
        values: 0,
    };
    constructor.value(0)
}

struct Constructor<'a> {
    document: &'a Document,
    /// The collections around the value that is next.
    open: Vec<NodeId>,
    values: usize,
}

impl Constructor<'_> {
    fn count(&mut self, values: usize) -> Result<(), YamlError> {
        self.values += values;
        if self.values > MOST_VALUES || self.open.len() > MOST_LEVELS {
            return Err(YamlError::TooLarge);
        }
        Ok(())
    }

    fn value(&mut self, id: NodeId) -> Result<Yaml, YamlError> {
        self.count(1)?;
        let node = &self.document.nodes[id];
        let line = node.line;
        let is_again = self.open.contains(&id);
        match (&node.kind, node.tag) {
            (Kind::Scalar(text), tag) => {
                value(tag, text, self.document.rules).map_err(|class| match class {
                    "ConstructorError" => YamlError::Constructor {
                        problem: "could not determine a constructor for the tag",
                        line,
                    },
                    class => YamlError::Value { class, line },
                })
            }
            (Kind::List(_), Tag::Seq) if is_again => Ok(Yaml::ListAgain),
            (Kind::Map(_), Tag::Map) if is_again => Ok(Yaml::MapAgain),
            (Kind::List(items), Tag::Seq) => {
                self.open.push(id);
                let items = items.iter().map(|item| self.value(*item));
                let items: Result<_, _> = items.collect();
                self.open.pop();
                Ok(Yaml::List(items?))
            }
            (Kind::Map(_), Tag::Map) => {
                self.open.push(id);
                let map = self.map(id);
                self.open.pop();
                map
            }
            (Kind::List(_) | Kind::Map(_), _) => Err(YamlError::Constructor {
                problem: "could not determine a constructor for the tag",
                line,
            }),
        }
    }

    fn map(&mut self, id: NodeId) -> Result<Yaml, YamlError> {
        let (merged, own) = self.flatten(id, &mut Vec::new())?;
        // As in Hermes, a map with the pairs of another one can have a key two times.
        let is_strict = merged.is_empty();
        let mut map = IndexMap::new();
        for (key_node, value_node) in merged.into_iter().chain(own) {
            let line = self.document.nodes[key_node].line;
            let key = match &self.document.nodes[key_node] {
                Node {
                    tag: Tag::Value,
                    kind: Kind::Scalar(text),
                    ..
                } => Yaml::Text(text.clone()),
                _ => self.value(key_node)?,
            };
            let identity = identity(&key, line)?;
            let value = self.value(value_node)?;
            match map.entry(identity) {
                Entry::Occupied(_) if is_strict => return Err(YamlError::DuplicateKey { line }),
                Entry::Occupied(mut entry) => {
                    let (_, old) = entry.get_mut();
                    *old = value;
                }
                Entry::Vacant(entry) => {
                    entry.insert((key, value));
                }
            }
        }
        Ok(Yaml::Map(map.into_values().collect()))
    }

    /// The pairs that `<<` takes over, and those of the map itself. `around` has the maps that wait for this one.
    fn flatten(
        &mut self,
        id: NodeId,
        around: &mut Vec<NodeId>,
    ) -> Result<(Vec<Pair>, Vec<Pair>), YamlError> {
        let document = &self.document.nodes;
        let Kind::Map(pairs) = &document[id].kind else {
            return Err(YamlError::Constructor {
                problem: "expected a mapping for merging",
                line: document[id].line,
            });
        };
        let is_merge = |pair: &&Pair| document[pair.0].tag == Tag::Merge;
        let own = pairs.iter().filter(|pair| !is_merge(pair)).copied();
        let own: Vec<_> = own.collect();
        let mut merged = Vec::new();
        if around.contains(&id) {
            return Ok((merged, own));
        }
        around.push(id);
        for (key, source) in pairs.iter().filter(is_merge) {
            if !merged.is_empty() {
                return Err(YamlError::DuplicateKey {
                    line: document[*key].line,
                });
            }
            // The first map of a list wins, so it comes last.
            let sources = match &document[*source].kind {
                Kind::List(sources) => sources.iter().rev().copied().collect(),
                _ => vec![*source],
            };
            for source in sources {
                let (first, last) = self.flatten(source, around)?;
                self.count(1 + first.len() + last.len())?;
                merged.extend(first);
                merged.extend(last);
            }
        }
        around.pop();
        Ok((merged, own))
    }
}

/// Two keys are the same for Python if this text is the same. `1`, `1.0` and `true` are one key.
fn identity(key: &Yaml, line: usize) -> Result<String, YamlError> {
    match key {
        Yaml::Bool(is_one) => Ok(u8::from(*is_one).to_string()),
        Yaml::Float(number) if number.fract() == 0.0 => Ok(format!("{:.0}", number + 0.0)),
        Yaml::Float(number) => Ok(float_repr(*number)),
        Yaml::List(items) => {
            let is_flat = |item: &Yaml| {
                !matches!(
                    item,
                    Yaml::List(_) | Yaml::Map(_) | Yaml::ListAgain | Yaml::MapAgain
                )
            };
            if !items.iter().all(is_flat) {
                return Err(YamlError::Value {
                    class: "TypeError",
                    line,
                });
            }
            let items = items.iter().map(|item| identity(item, line));
            Ok(format!(
                "({})",
                items.collect::<Result<Vec<_>, _>>()?.join(", ")
            ))
        }
        Yaml::Map(_) | Yaml::ListAgain | Yaml::MapAgain => Err(YamlError::Constructor {
            problem: "found unhashable key",
            line,
        }),
        other => Ok(other.to_string()),
    }
}
