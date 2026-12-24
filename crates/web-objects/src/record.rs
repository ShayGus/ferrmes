//! An object that only has fields, such as a time limit.

use std::sync::Mutex;

use ferrmes_objects::{Object, Val};

use crate::common::lock;

/// Fields that everybody can read and change.
pub(crate) struct Record {
    class: &'static str,
    fields: Mutex<Vec<(&'static str, Val)>>,
}

impl Record {
    pub(crate) fn of(
        class: &'static str,
        fields: impl IntoIterator<Item = (&'static str, Val)>,
    ) -> Val {
        Val::object(Self {
            class,
            fields: Mutex::new(fields.into_iter().collect()),
        })
    }
}

impl Object for Record {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let fields = lock(&self.fields);
        fields
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| value.clone())
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let mut fields = lock(&self.fields);
        let field = fields.iter_mut().find(|(known, _)| *known == name);
        field.map(|(_, old)| *old = value).is_some()
    }

    fn repr(&self) -> Option<String> {
        let fields = lock(&self.fields);
        let fields: Vec<_> = fields
            .iter()
            .map(|(name, value)| format!("{name}={}", value.repr()))
            .collect();
        let name = self.class.rsplit(':').next().unwrap_or_default();
        Some(format!("{name}({})", fields.join(", ")))
    }

    /// Two of them are equal when their fields are.
    fn key(&self) -> Option<Val> {
        let fields = lock(&self.fields);
        let values = fields.iter().map(|(_, value)| value.clone());
        Some(Val::tuple([self.class.into()].into_iter().chain(values)))
    }
}

/// A field of an object, and `None` for anything else.
pub(crate) fn field(value: &Val, name: &str) -> Val {
    match value {
        Val::Object(object) => object.get(name).unwrap_or_default(),
        _ => Val::None,
    }
}
