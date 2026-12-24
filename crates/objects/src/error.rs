//! The errors of Hermes and of Python.

use std::{
    fmt,
    sync::{Arc, Mutex},
};

use futures_util::future::BoxFuture;

use crate::{
    Args, Object, Result, Val, World,
    above::find,
    builtins::{class_of_number, complete, is_class_value},
    value::lock,
};

/// An error object. A clone is the same object.
#[derive(Clone)]
pub struct Error(pub(crate) Arc<ErrorObject>);

pub struct ErrorObject {
    class: String,
    args: Mutex<Vec<Val>>,
    fields: Mutex<Vec<(String, Val)>>,
    cause: Mutex<Option<Error>>,
    /// `str(error)` of a class that makes it from its fields.
    text: Option<String>,
}

impl ErrorObject {
    /// `Class.__init__(self, *args)`.
    pub(crate) fn start(&self, args: Vec<Val>) {
        complete(self, &args);
        *lock(&self.args) = args;
    }

    pub(crate) fn set_cause(&self, cause: Error) {
        *lock(&self.cause) = Some(cause);
    }

    /// The arguments, the fields and the cause.
    pub(crate) fn parts(&self) -> (Vec<Val>, Vec<(String, Val)>, Option<Error>) {
        (
            lock(&self.args).clone(),
            lock(&self.fields).clone(),
            lock(&self.cause).clone(),
        )
    }
}

impl Error {
    /// An error of this class, such as `telegram.error:BadRequest`, with its text.
    pub fn new(class: &str, text: impl Into<Val>) -> Self {
        Self::with_args(class, vec![text.into()])
    }

    pub fn with_args(class: &str, args: Vec<Val>) -> Self {
        // `OSError(2, "...")` is a `FileNotFoundError`.
        let class = match args.as_slice() {
            [number, _, ..] if class == "builtins:OSError" && number.int().is_some() => {
                class_of_number(number.int().unwrap_or_default())
            }
            _ => class,
        };
        let class = if class == "asyncio.exceptions:CancelledError" {
            "asyncio.exceptions:CancelledError"
        } else {
            class
        };
        let object = ErrorObject {
            class: class.to_owned(),
            args: Mutex::default(),
            fields: Mutex::default(),
            cause: Mutex::default(),
            text: None,
        };
        object.start(args);
        Self(Arc::new(object))
    }

    /// The error of `raise value`. A class makes a new error.
    pub async fn from_value(value: &Val, world: &World) -> Result<Self> {
        let made = if is_class_value(value) {
            world.call(value, "__call__", Args::default()).await?
        } else {
            value.clone()
        };
        let error = made.as_object::<ErrorObject>().map(Self);
        error.ok_or_else(|| {
            Self::new(
                "builtins:TypeError",
                "exceptions must derive from BaseException",
            )
        })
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

    /// The error in a value.
    pub fn of(value: &Val) -> Option<Self> {
        value.as_object::<ErrorObject>().map(Self)
    }

    pub fn args(&self) -> Vec<Val> {
        lock(&self.0.args).clone()
    }

    pub fn fields(&self) -> Vec<(String, Val)> {
        lock(&self.0.fields).clone()
    }

    pub fn field(&self, name: &str) -> Option<Val> {
        self.0.get(name)
    }

    /// `error.__cause__`.
    pub fn cause(&self) -> Option<Self> {
        lock(&self.0.cause).clone()
    }

    pub fn set_cause(&self, cause: Self) {
        self.0.set_cause(cause);
    }

    /// The error for a field or a method that an object of this class does not have.
    pub fn no_field(class: &str, name: &str) -> Self {
        let class = Self::shown_class(class);
        Self::new(
            "builtins:AttributeError",
            format!("'{class}' object has no attribute '{name}'"),
        )
    }

    /// The name of a class in the text of an error. Python shows the module only for a class that is written in C.
    pub fn shown_class(class: &str) -> String {
        let whole = class.replace(':', ".");
        let is_c = [
            "collections.deque",
            "datetime.",
            "decimal.",
            "functools.",
            "itertools.",
            "operator.",
            "re.",
            "types.",
        ];
        let is_c = is_c.iter().any(|module| whole.starts_with(module));
        if is_c && whole != "types.NoneType" {
            whole
        } else {
            let short = class.rsplit([':', '.']).next();
            short.unwrap_or(class).to_owned()
        }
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

    /// A field, or a name of a class of Hermes.
    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if let Some(value) = self.get(name) {
                return Ok(Some(value));
            }
            let Some(of) = world.class(&self.class) else {
                return Ok(None);
            };
            let bases = of.bases().iter().map(String::as_str);
            let bases = bases.filter(|base| world.class(base).is_some());
            let line = std::iter::once(of.name.as_str()).chain(bases);
            find(line, &of, &Val::Object(Arc::clone(&self) as _), name, world).await
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match Arc::clone(&self).look(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None => world.common(&Val::Object(self), name, args).await,
            }
        })
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "args" => return Some(Val::tuple(lock(&self.args).iter().cloned())),
            "__cause__" | "__context__" => return Some(lock(&self.cause).clone().into()),
            "__traceback__" => return Some(Val::None),
            _ => {}
        }
        let fields = lock(&self.fields);
        fields
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.clone())
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "args" {
            *lock(&self.args) = match &value {
                Val::Tuple(items) => items.to_vec(),
                Val::List(items) => items.items().clone(),
                other => vec![other.clone()],
            };
            return true;
        }
        let mut fields = lock(&self.fields);
        match fields.iter_mut().find(|(known, _)| known == name) {
            Some((_, old)) => *old = value,
            None => fields.push((name.to_owned(), value)),
        }
        true
    }

    fn text(&self) -> Option<String> {
        if let Some(text) = &self.text {
            return Some(text.clone());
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
