//! The keys of a dictionary and of a set.

use std::hash::{Hash, Hasher};

use indexmap::IndexMap;

use crate::Val;

/// The content of a dictionary, in the order in which the keys came.
pub type Table = IndexMap<Key, Val>;

/// What a table has under a name.
pub(crate) fn of_name<'a>(table: &'a Table, name: &str) -> Option<&'a Val> {
    table.get(&Key::from(name))
}

/// A value as a key. Two keys are the same when `==` of Python says so: `1`, `1.0` and `True` are one key.
#[derive(Clone)]
pub struct Key(pub Val);

impl Key {
    pub fn text(&self) -> Option<&str> {
        self.0.text()
    }
}

impl<T: Into<Val>> From<T> for Key {
    fn from(value: T) -> Self {
        Self(value.into())
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.0.is_equal(&other.0)
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.add_to(state);
    }
}
