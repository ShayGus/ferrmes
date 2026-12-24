//! The types of this package as live objects of the gateway, with the names of `discord.py`.

mod bot;
mod errors;
mod forms;
mod messages;
mod parts;
mod people;
mod places;
mod sends;
mod slash;
#[cfg(test)]
mod tests;
mod used;
mod voice;

use crate::model::Id;
use chrono::Utc;
use ferrmes_objects::{Args, DateTime, Error, Names, Object, Result, Val, World, moment::Fixed};
use futures_util::future::BoxFuture;
use std::sync::Arc;

pub use parts::Permissions;
pub use sends::{changes, draft, message, view_of};

/// The names of `discord.py` that are Rust.
pub const NAMES: &[Names] = &[
    bot::NAMES,
    errors::NAMES,
    forms::NAMES,
    messages::NAMES,
    parts::NAMES,
    people::NAMES,
    places::NAMES,
    slash::NAMES,
    used::NAMES,
    voice::NAMES,
];

/// The error of Python for a method that an object does not have.
fn no_method<T>(class: &str, name: &str) -> Result<T> {
    let class = class.rsplit([':', '.']).next().unwrap_or(class);
    Err(Error::new(
        "builtins:AttributeError",
        format!("'{class}' object has no attribute '{name}'"),
    ))
}

/// A class that only Discord makes.
fn not_made(_: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async {
        Err(Error::new(
            "builtins:TypeError",
            "Only Discord makes this object",
        ))
    })
}

/// The same object as before for the gateway.
fn same<T: Object>(object: &Arc<T>) -> Val {
    Val::Object(Arc::clone(object) as Arc<dyn Object>)
}

fn all<T: Object>(objects: impl IntoIterator<Item = Arc<T>>) -> Val {
    objects
        .into_iter()
        .map(|object| Val::Object(object))
        .collect()
}

/// What `==` and `hash` use: a person is not equal to a channel with the same number.
fn key(what: &str, id: Id) -> Val {
    Val::tuple([what.into(), id.into()])
}

fn time(at: Option<chrono::DateTime<Utc>>) -> Val {
    at.map_or(Val::None, |at| {
        Val::object(DateTime::new(at.naive_utc(), Some(Fixed::utc())))
    })
}

/// The id in a value: a number, or an object of Discord with an id.
fn id_of(value: &Val) -> Result<Id> {
    let number = match value {
        Val::Object(object) => object.get("id").and_then(|id| id.int()),
        Val::Text(text) => text.parse().ok(),
        _ => value.int(),
    };
    let id = number.and_then(|number| Id::try_from(number).ok());
    id.ok_or_else(|| Error::new("builtins:TypeError", format!("{} has no id", value.repr())))
}

/// An argument that has only a name, also when it is `None`.
fn given<'a>(args: &'a Args, name: &str) -> Option<&'a Val> {
    args.named
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value)
}

/// `str(value)` of an argument. `None` is no text.
fn text_of(value: Option<&Val>) -> Option<String> {
    value.filter(|value| !value.is_none()).map(Val::to_text)
}

/// The argument `reason`.
fn reason(args: &Args) -> Option<String> {
    text_of(args.named("reason"))
}
