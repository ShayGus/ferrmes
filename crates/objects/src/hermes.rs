//! What the modules of Hermes hold after their import, see `test-kit/snapshot.py`.

use std::{collections::HashMap, sync::LazyLock};

use serde::{Deserialize, Deserializer};
use serde_json::{Value, value::RawValue};

const TEXT: &str = include_str!("hermes.json");

/// The file, with each entry still as text. A gateway needs only a part of them.
#[derive(Deserialize)]
struct File {
    #[serde(borrow)]
    modules: HashMap<&'static str, &'static RawValue>,
    #[serde(borrow)]
    classes: HashMap<&'static str, &'static RawValue>,
    #[serde(borrow)]
    functions: HashMap<&'static str, &'static RawValue>,
    #[serde(borrow)]
    objects: Vec<&'static RawValue>,
}

static FILE: LazyLock<File> = LazyLock::new(|| {
    // `test-kit/snapshot.py` wrote it, and a test reads all of it.
    serde_json::from_str(TEXT).unwrap_or_else(|error| {
        tracing::error!(%error, "the list of the names of Hermes is broken");
        File {
            modules: HashMap::new(),
            classes: HashMap::new(),
            functions: HashMap::new(),
            objects: Vec::new(),
        }
    })
});

/// A class of Hermes.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct ClassText {
    /// The classes that it comes from, in the order in which Python looks for a name.
    pub(crate) bases: Vec<String>,
    /// It is there for a dataclass.
    pub(crate) record: Option<RecordText>,
    pub(crate) fields: Vec<FieldText>,
    pub(crate) members: Vec<(String, Value)>,
    /// It is there for an enumeration of the Python program. The members of the others are in `members`.
    #[serde(skip)]
    pub(crate) is_enumeration: bool,
    /// The fields of a named tuple.
    pub(crate) tuple: Vec<String>,
    pub(crate) defaults: HashMap<String, Value>,
    pub(crate) names: HashMap<String, NameText>,
}

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct RecordText {
    pub(crate) eq: bool,
    #[serde(default)]
    pub(crate) frozen: bool,
    /// The class has the fields and the methods of a dataclass that it comes from.
    #[serde(default)]
    pub(crate) of_base: bool,
}

#[derive(Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the options of `dataclasses.field`"
)]
pub(crate) struct FieldText {
    pub(crate) name: String,
    #[serde(default, rename = "type")]
    pub(crate) kind: Value,
    #[serde(default, deserialize_with = "there")]
    pub(crate) default: Option<Value>,
    /// The function that makes the default.
    #[serde(default)]
    pub(crate) make: Option<Value>,
    #[serde(default = "yes")]
    pub(crate) init: bool,
    #[serde(default = "yes")]
    pub(crate) repr: bool,
    #[serde(default = "yes")]
    pub(crate) compare: bool,
    #[serde(default)]
    pub(crate) named: bool,
    #[serde(default, rename = "only init")]
    pub(crate) is_only_init: bool,
}

impl FieldText {
    /// A field of a class that is not of the gateway.
    pub(crate) fn named(name: String) -> Self {
        Self {
            name,
            kind: Value::Null,
            default: None,
            make: None,
            init: true,
            repr: true,
            compare: true,
            named: false,
            is_only_init: false,
        }
    }
}

/// A default that is there. `null` is `None` of Python, and that is something else than no default.
fn there<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(from).map(Some)
}

const fn yes() -> bool {
    true
}

/// A name in a class: a method, or another value.
#[derive(Deserialize)]
pub(crate) struct NameText {
    #[serde(rename = "is")]
    pub(crate) kind: Kind,
    #[serde(default, rename = "fn")]
    pub(crate) function: Value,
    #[serde(default)]
    pub(crate) set: Value,
    #[serde(default)]
    pub(crate) value: Value,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Method,
    Static,
    Class,
    Property,
    Cached,
    Value,
}

/// A function of Hermes.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct FunctionText {
    #[serde(rename = "is")]
    pub(crate) kinds: Vec<String>,
    /// The name, the kind and the default of each parameter.
    pub(crate) params: Vec<Param>,
    /// What a function in a function has from the one around it.
    pub(crate) around: HashMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(from = "Vec<Value>")]
pub(crate) struct Param {
    pub(crate) name: String,
    /// `*`, `**`, `=` for one that needs its name, `/` for one that has no name, or nothing.
    pub(crate) kind: String,
    pub(crate) default: Option<Value>,
}

impl From<Vec<Value>> for Param {
    fn from(parts: Vec<Value>) -> Self {
        let mut parts = parts.into_iter();
        let mut text = || {
            parts
                .next()
                .and_then(|part| part.as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        let (name, kind) = (text(), text());
        Self {
            name,
            kind,
            default: parts.next(),
        }
    }
}

fn read<'a, T: Deserialize<'a>>(name: &str, text: &'a RawValue) -> Option<T> {
    let value = serde_json::from_str(text.get());
    value
        .inspect_err(|error| tracing::error!(name, %error, "a name of Hermes is broken"))
        .ok()
}

/// The names of a module in their order.
pub(crate) fn module(name: &str) -> Option<serde_json::Map<String, Value>> {
    read(name, FILE.modules.get(name)?)
}

pub(crate) fn has_module(name: &str) -> bool {
    FILE.modules.contains_key(name)
}

/// Whether the module is a part of the gateway. All of its functions must be in Rust, those of another module can be in
/// the Python program.
pub(crate) fn is_gateway(module: &str) -> bool {
    let folder = module.split('.').next().unwrap_or_default();
    ["gateway", "tui_gateway"].contains(&folder) || module.starts_with("plugins.platforms.")
}

pub(crate) fn class(name: &str) -> Option<ClassText> {
    read(name, FILE.classes.get(name)?)
}

pub(crate) fn function(name: &str) -> Option<FunctionText> {
    read(name, FILE.functions.get(name)?)
}

pub(crate) fn functions() -> impl Iterator<Item = &'static str> {
    FILE.functions.keys().copied()
}

/// The object with this number, see `objects` in `snapshot.py`.
pub(crate) fn object(number: usize) -> Option<Value> {
    read("object", FILE.objects.get(number)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_the_file_can_be_read() {
        assert!(FILE.modules.len() > 700);
        assert!(FILE.modules.keys().all(|name| module(name).is_some()));
        assert!(FILE.classes.keys().all(|name| class(name).is_some()));
        assert!(FILE.functions.keys().all(|name| function(name).is_some()));
        assert!((0..FILE.objects.len()).all(|number| object(number).is_some()));
    }
}
