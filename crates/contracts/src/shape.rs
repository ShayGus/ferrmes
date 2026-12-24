//! The shapes in `contracts.json`.

use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::Value;

/// The fields of one class.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub fields: Vec<Field>,
    /// What happens with a field that the class does not have.
    pub extra: Extra,
    /// Whether a field with an alias can also come under its own name.
    pub by_name: bool,
    /// Whether an object with the same fields is a message too.
    pub attributes: bool,
    /// Whether it is a dataclass.
    pub record: bool,
    /// The message is this value itself.
    pub root: Option<Kind>,
    /// A function of Hermes that looks at the whole message at the end.
    pub after: Option<String>,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Extra {
    #[default]
    Ignore,
    Allow,
    Forbid,
}

#[derive(Deserialize)]
pub struct Field {
    pub name: String,
    pub alias: Option<String>,
    /// Whether `model_dump` leaves it out.
    #[serde(default)]
    pub hidden: bool,
    /// `null` is `None` of Python, and that is something else than no default.
    #[serde(default, deserialize_with = "there")]
    pub default: Option<Value>,
    pub kind: Kind,
}

impl Field {
    /// The name of the field in a message.
    pub fn outside(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
pub struct Size {
    #[serde(rename = "min_length")]
    pub min: Option<usize>,
    #[serde(rename = "max_length")]
    pub max: Option<usize>,
}

/// What a value must be.
#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Kind {
    Any,
    None,
    Bool,
    Str {
        #[serde(flatten)]
        size: Size,
        pattern: Option<Pattern>,
    },
    Int {
        ge: Option<i64>,
        le: Option<i64>,
    },
    Float {
        ge: Option<f64>,
    },
    Maybe {
        of: Box<Self>,
    },
    List {
        of: Box<Self>,
        #[serde(flatten)]
        size: Size,
    },
    Dict {
        /// The keys and the values.
        of: Box<(Self, Self)>,
        #[serde(flatten)]
        size: Size,
    },
    Literal {
        values: Vec<Value>,
    },
    Enum {
        name: String,
        values: Vec<Value>,
    },
    /// Each choice has a name for the place of an error.
    Union {
        of: Vec<(String, Self)>,
    },
    /// The value of one field says which choice it is.
    Tagged {
        by: String,
        of: Vec<(String, Self)>,
    },
    Model {
        name: String,
    },
}

pub struct Pattern(pub Regex);

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        Regex::new(&text).map(Self).map_err(D::Error::custom)
    }
}

fn there<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(from).map(Some)
}

/// A test reads the file, so it is always good here.
static SHAPES: LazyLock<HashMap<String, Shape>> =
    LazyLock::new(|| serde_json::from_str(TEXT).unwrap_or_default());

const TEXT: &str = include_str!("contracts.json");

pub fn shape(name: &str) -> Option<&'static Shape> {
    SHAPES.get(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_all_shapes() {
        let all = serde_json::from_str::<HashMap<String, Shape>>(TEXT).unwrap();
        assert!(all.len() > 900);
    }
}
