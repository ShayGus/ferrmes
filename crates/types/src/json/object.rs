use indexmap::IndexMap;
use rustpython_wtf8::{Wtf8, Wtf8Buf};
use serde_json::{Map, Value};

use super::Json;

/// The members of a JSON object, in the order of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JsonObject(IndexMap<Wtf8Buf, Json>);

impl JsonObject {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Json> {
        self.0.get(Wtf8::new(name))
    }

    /// A name that is there keeps its place and gets the new value.
    pub fn insert(&mut self, name: &str, value: Json) {
        self.0.insert(name.into(), value);
    }

    pub fn remove(&mut self, name: &str) -> Option<Json> {
        self.0.shift_remove(Wtf8::new(name))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Wtf8, &Json)> {
        self.0.iter().map(|(name, value)| (&**name, value))
    }
}

impl FromIterator<(Wtf8Buf, Json)> for JsonObject {
    fn from_iter<I: IntoIterator<Item = (Wtf8Buf, Json)>>(members: I) -> Self {
        Self(members.into_iter().collect())
    }
}

impl From<Map<String, Value>> for JsonObject {
    fn from(members: Map<String, Value>) -> Self {
        members
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }
}
