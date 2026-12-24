//! The members of an enumeration, such as the chat apps. Hermes adds a member for the app of a plugin while it runs, so
//! the tables are dictionaries that Hermes can change, as in the module `enum` of Python.

use std::sync::Arc;

use crate::{
    Dict, Error, Key, List, Result, Val, World,
    classes::{Class, Instance, short},
};

/// `_member_map_`, `_value2member_map_` and `_member_names_` of a class.
#[derive(Default)]
pub(crate) struct Members {
    by_name: Arc<Dict>,
    by_value: Arc<Dict>,
    /// The names that count: not a second name for a value, and not a member that came later.
    names: Arc<List>,
}

impl Members {
    pub(crate) fn read(
        class: &Arc<Class>,
        texts: &[(String, serde_json::Value)],
        world: &World,
    ) -> Self {
        let all = Self::default();
        for (name, value) in texts {
            let value = world.read(value);
            if let Some(known) = all.of_value(&value) {
                all.by_name.put(name.as_str(), known);
            } else {
                all.names.items().push(name.as_str().into());
                all.add(class, name, value);
            }
        }
        all
    }

    /// Makes one more member.
    pub(crate) fn add(&self, class: &Arc<Class>, name: &str, value: Val) -> Val {
        let object = Instance::empty(class);
        object.fields().insert("_name_".into(), name.into());
        object.fields().insert("_value_".into(), value.clone());
        let member = Val::Object(object);
        self.by_name.put(name, member.clone());
        self.by_value.put(value, member.clone());
        member
    }

    pub(crate) fn of_name(&self, name: &str) -> Option<Val> {
        self.by_name.get(name)
    }

    /// The member for a value, or for a member itself.
    pub(crate) fn of_value(&self, value: &Val) -> Option<Val> {
        if let Some(member) = self.by_value.items().get(&Key(value.clone())) {
            return Some(member.clone());
        }
        let members = self.by_name.items();
        members
            .values()
            .find(|member| member.is_equal(value))
            .cloned()
    }

    /// The members that `list(Class)` gives.
    pub(crate) fn all(&self) -> Vec<Val> {
        let names = self.names.items().clone();
        names
            .iter()
            .filter_map(|name| self.of_name(name.text()?))
            .collect()
    }

    /// The tables under their names in Python.
    pub(crate) fn table(&self, name: &str) -> Option<Val> {
        Some(match name {
            "__members__" | "_member_map_" => Val::Dict(Arc::clone(&self.by_name)),
            "_value2member_map_" => Val::Dict(Arc::clone(&self.by_value)),
            "_member_names_" => Val::List(Arc::clone(&self.names)),
            _ => return None,
        })
    }
}

/// The error of `Class(value)` for a value that no member has.
pub(crate) fn not_valid(value: &Val, class: &Class) -> Result {
    let text = format!("{} is not a valid {}", value.repr(), short(&class.name));
    Err(Error::new("builtins:ValueError", text))
}
