//! How `wire.py` writes the values of Python that JSON does not have.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// An object that stays in Python. Rust can call its methods with [`super::Call::python`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::gateway) enum Object {
    Of {
        #[serde(rename = "$ref")]
        id: u64,
    },
    /// What the function got as this argument, or a field of it, such as `event.source`.
    Argument {
        #[serde(rename = "$arg")]
        name: String,
    },
    /// A name of a module, such as `agent.i18n:t`.
    Name {
        #[serde(rename = "$class")]
        name: String,
    },
}

impl Object {
    pub(in crate::gateway) fn argument(name: &str) -> Self {
        let name = name.to_owned();
        Self::Argument { name }
    }

    pub(in crate::gateway) fn name(name: &str) -> Self {
        let name = name.to_owned();
        Self::Name { name }
    }
}

/// A `Path`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct HermesPath {
    #[serde(rename = "$path")]
    pub(in crate::gateway) path: PathBuf,
}

/// A `tuple`. `T` is a Rust tuple or a `Vec`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Tuple<T> {
    #[serde(rename = "$tuple")]
    pub(in crate::gateway) items: T,
}

/// A `set` or a `frozenset`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "the next functions need it")]
pub(in crate::gateway) struct Set<T> {
    #[serde(rename = "$set")]
    pub(in crate::gateway) items: Vec<T>,
    #[serde(rename = "frozen", default)]
    pub(in crate::gateway) is_frozen: bool,
}

/// A member of an enumeration.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Member<T> {
    /// The module and the class, such as `gateway.config:Platform`.
    #[serde(rename = "$enum")]
    pub(in crate::gateway) class: String,
    #[serde(rename = "v")]
    pub(in crate::gateway) value: T,
}

/// A record: a dataclass or a named tuple.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway) struct Record<T> {
    /// The module and the class, such as `gateway.session:SessionSource`.
    #[serde(rename = "$")]
    pub(in crate::gateway) class: String,
    #[serde(rename = "f")]
    pub(in crate::gateway) fields: T,
}
