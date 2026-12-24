//! Members of the enumerations of numbers that Python's modules have, such as `signal.SIGTERM`.

use crate::prelude::*;

/// A member is equal to its number.
pub(crate) struct Member {
    pub(crate) class: &'static str,
    pub(crate) name: &'static str,
    pub(crate) value: i32,
}

impl Object for Member {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" | "_name_" => Some(self.name.into()),
            "value" | "_value_" => Some(self.value.into()),
            _ => None,
        }
    }

    fn text(&self) -> Option<String> {
        Some(self.value.to_string())
    }

    fn repr(&self) -> Option<String> {
        let class = self.class.rsplit(':').next().unwrap_or_default();
        Some(format!("<{class}.{}: {}>", self.name, self.value))
    }

    fn key(&self) -> Option<Val> {
        Some(self.value.into())
    }

    fn is_true(&self) -> bool {
        self.value != 0
    }

    /// A rule only wants the number.
    fn plain(&self) -> Option<Val> {
        Some(self.value.into())
    }
}
