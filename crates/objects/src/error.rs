//! The errors of Hermes and of Python.

use std::{
    fmt,
    sync::{Arc, Mutex},
};

use crate::{Object, Val, value::lock};

/// An error object. A clone is the same object.
#[derive(Clone)]
pub struct Error(pub(crate) Arc<ErrorObject>);

pub struct ErrorObject {
    class: String,
    args: Mutex<Vec<Val>>,
    fields: Mutex<Vec<(String, Val)>>,
    /// `str(error)`, when the class has its own way to make it.
    text: Option<String>,
}

impl Error {
    /// An error of this class, such as `telegram.error:BadRequest`, with its text.
    pub fn new(class: &str, text: impl Into<Val>) -> Self {
        Self::with_args(class, vec![text.into()])
    }

    pub fn with_args(class: &str, args: Vec<Val>) -> Self {
        Self(Arc::new(ErrorObject {
            class: class.to_owned(),
            args: Mutex::new(args),
            fields: Mutex::default(),
            text: None,
        }))
    }

    /// Gives the error a field, such as `retry_after`.
    #[must_use]
    pub fn with(self, name: &str, value: impl Into<Val>) -> Self {
        self.0.set(name, value.into());
        self
    }

    /// Gives the error its own `str(error)`, for a class that makes it from its fields.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        if let Some(error) = Arc::get_mut(&mut self.0) {
            error.text = Some(text.into());
        }
        self
    }

    /// The error for a field or a method that an object of this class does not have.
    pub fn no_field(class: &str, name: &str) -> Self {
        let whole = class.replace(':', ".");
        // Python shows the module only for a class that is written in C.
        let is_c = [
            "collections.deque",
            "datetime.",
            "functools.",
            "itertools.",
            "operator.",
            "re.",
            "types.",
        ];
        let class = if is_c.iter().any(|module| whole.starts_with(module)) {
            &whole
        } else {
            class.rsplit([':', '.']).next().unwrap_or(class)
        };
        Self::new(
            "builtins:AttributeError",
            format!("'{class}' object has no attribute '{name}'"),
        )
    }

    /// The module and the class.
    pub fn class(&self) -> &str {
        &self.0.class
    }

    /// `str(error)`.
    pub fn text(&self) -> String {
        self.0.text().unwrap_or_default()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{}: {}", self.class(), self.text())
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, to)
    }
}

impl std::error::Error for Error {}

impl Object for ErrorObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        if name == "args" {
            return Some(Val::tuple(lock(&self.args).iter().cloned()));
        }
        let fields = lock(&self.fields);
        fields
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.clone())
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let mut fields = lock(&self.fields);
        match fields.iter_mut().find(|(known, _)| known == name) {
            Some((_, old)) => *old = value,
            None => fields.push((name.to_owned(), value)),
        }
        true
    }

    fn text(&self) -> Option<String> {
        if self.text.is_some() {
            return self.text.clone();
        }
        if let (Some(number), Some(text)) = (self.get("errno"), self.get("strerror"))
            && self.class.starts_with("builtins:")
        {
            let file = self
                .get("filename")
                .map_or_default(|file| format!(": {}", file.repr()));
            return Some(format!(
                "[Errno {}] {}{file}",
                number.to_text(),
                text.to_text()
            ));
        }
        Some(match lock(&self.args).as_slice() {
            [] => String::new(),
            [key] if self.class == "builtins:KeyError" => key.repr(),
            [text] => text.to_text(),
            args => Val::tuple(args.iter().cloned()).repr(),
        })
    }

    fn repr(&self) -> Option<String> {
        let args: Vec<_> = lock(&self.args).iter().map(Val::repr).collect();
        let class = self.class.rsplit([':', '.']).next().unwrap_or_default();
        Some(format!("{class}({})", args.join(", ")))
    }
}
