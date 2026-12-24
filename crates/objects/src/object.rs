//! What an object of the store can do. A Rust type becomes an object of Hermes with [`Object`].

use std::{any::Any, sync::Arc};

use futures_util::future::BoxFuture;

use crate::{Body, Error, Val, World};

/// What a function gives, or the error that it raises.
pub type Result<T = Val> = std::result::Result<T, Error>;

/// An object whose fields and methods are Rust, such as the bot of a chat app.
pub trait Object: Any + Send + Sync {
    /// The module and the class, such as `telegram:Bot`. The list of the names has the classes that it comes from, see
    /// [`Native::Class`].
    fn class(&self) -> &str;

    /// The parts of a value that a rule gets as a copy, such as a connection of `psutil`.
    fn parts(&self) -> Option<Vec<(String, Val)>> {
        None
    }

    /// `object.name`. `None` means that there is no such field.
    fn get(&self, _name: &str) -> Option<Val> {
        None
    }

    /// `object.name = value`. `false` means that Hermes cannot change it.
    fn set(&self, _name: &str, _value: Val) -> bool {
        false
    }

    /// `del object.name`. `false` means that there is no such field.
    fn remove(&self, _name: &str) -> bool {
        false
    }

    /// The same as [`Self::get`] for a field that needs work, such as a property of a class of Hermes.
    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        _world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move { Ok(self.get(name)) })
    }

    /// Whether the object has this method, for `hasattr` and for a method that Hermes gives to another function.
    fn has(&self, _name: &str) -> bool {
        false
    }

    /// `object.name(...)`. The name of a call of the object itself is `__call__`. An `async` method gives
    /// [`World::later`] at once, as in Python, and does its work when somebody waits for it. `async with` calls
    /// `__aenter__` and `__aexit__`, and `async for` calls `__aiter__` and `__anext__`.
    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move { Err(Error::no_field(self.class(), name)) })
    }

    /// `str(object)`. `None` means the usual text with the class and a number.
    fn text(&self) -> Option<String> {
        None
    }

    /// `repr(object)`. `None` means the usual text too.
    fn repr(&self) -> Option<String> {
        None
    }

    /// Whether the object is in the Python program with the agent.
    fn is_outside(&self) -> bool {
        false
    }

    /// The plain value of an object of the Python program, for a rule that only reads it, such as a dictionary of a class
    /// of its own.
    fn plain(&self) -> Option<Val> {
        None
    }

    /// How the Python program makes the same object, for a plugin: a function, such as `telegram:Update.de_json`, and its
    /// arguments.
    fn in_python(&self) -> Option<(String, Args)> {
        None
    }

    /// The value that `==` and `hash` use, for example the number of a chat. `None` means that the object is only equal
    /// to itself.
    fn key(&self) -> Option<Val> {
        None
    }

    /// `bool(object)`.
    fn is_true(&self) -> bool {
        true
    }
}

/// The arguments of a call.
#[derive(Clone, Default)]
pub struct Args {
    pub items: Vec<Val>,
    pub named: Vec<(String, Val)>,
}

impl Args {
    pub fn new(items: impl IntoIterator<Item = Val>) -> Self {
        let items = items.into_iter().collect();
        let named = Vec::new();
        Self { items, named }
    }

    /// One more argument with a name.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Val>) -> Self {
        self.named.push((name.to_owned(), value.into()));
        self
    }

    /// The argument that has this place or this name. `None` is also the answer for the value `None`.
    pub fn get(&self, place: usize, name: &str) -> Option<&Val> {
        let named = || {
            self.named
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, value)| value)
        };
        self.items
            .get(place)
            .or_else(named)
            .filter(|value| !value.is_none())
    }

    /// An argument that has only a name.
    pub fn named(&self, name: &str) -> Option<&Val> {
        self.get(usize::MAX, name)
    }

    /// The same, for an argument that must be there.
    pub fn need(&self, place: usize, name: &str) -> Result<&Val> {
        let missing = || {
            Error::new(
                "builtins:TypeError",
                format!("missing a required argument: '{name}'"),
            )
        };
        self.get(place, name).ok_or_else(missing)
    }

    /// A text that must be there.
    pub fn text(&self, place: usize, name: &str) -> Result<&str> {
        let value = self.need(place, name)?;
        value
            .text()
            .ok_or_else(|| Error::new("builtins:TypeError", format!("{name} is no text")))
    }
}

/// The Rust function behind a name.
pub type Function = for<'a> fn(Args, &'a World) -> BoxFuture<'a, Result>;

/// A name of a module that is Rust. Each package gives a list of its names.
pub enum Native {
    /// A function, such as `asyncio:sleep`.
    Function(Function),
    /// A class. `bases` are the classes that it comes from, the nearest first, without `builtins:object`. `make` is
    /// its constructor.
    Class {
        bases: &'static [&'static str],
        make: Function,
    },
    /// A class of errors, with the classes that it comes from.
    Error(&'static [&'static str]),
    /// Another value, such as `signal:SIGTERM`. The store makes it one time.
    Value(fn() -> Val),
    /// A value that the program can change, such as `sys:stdout`. The store asks for it each time.
    Changing(fn() -> Val),
    /// A field of a class that needs a call, such as `pathlib:PurePath.parent`.
    Field(fn(&Val, &World) -> Result),
    /// The code of a function of Hermes, see [`Body`]. The store knows its parameters from the list of Hermes.
    Code(Body),
    /// A second name for another name of the lists.
    Same(&'static str),
}

/// The names of a package: `("telegram:Bot", Native::Class { .. })`.
pub type Names = &'static [(&'static str, Native)];
