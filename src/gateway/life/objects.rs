//! Small steps with the objects of the gateway. Many functions of its life need them.

use serde::Serialize;
use serde_json::Value;

use crate::gateway::{
    commands::step::Step,
    python::is_true,
    rules::{live::Live, values::to_text},
};

/// Whether a field of the gateway is set. A gateway of a test does not have each field.
pub(super) async fn is_on(runner: &Live<'_>, name: &str) -> Step<bool> {
    let value: Option<Value> = runner.known_field(name).await?;
    Ok(value.is_some_and(|value| is_true(&value)))
}

/// The things of a list or of another group, each as an object.
pub(super) async fn things<'a>(group: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let list = group.other("builtins:list").part_of("", [group]).await?;
    let mut found = Vec::new();
    for index in 0..list.length().await? {
        found.extend(list.item(index).await?);
    }
    Ok(found)
}

/// The keys of a dictionary with their values.
pub(super) async fn pairs<'a>(all: &Live<'a>) -> Step<Vec<(Value, Option<Live<'a>>)>> {
    let mut found = Vec::new();
    for pair in things(&all.part_of("items", ()).await?).await? {
        found.push((pair.value(0).await?, pair.item(1).await?));
    }
    Ok(found)
}

/// The keys of a dictionary, or the things of another group, as values.
pub(super) async fn values(group: &Live<'_>) -> Step<Vec<Value>> {
    group.function("builtins:list", [group]).await
}

/// `self.__dict__.setdefault(name, usual)`. A gateway of a test gets the field only when somebody needs it.
pub(super) async fn state<'a>(
    runner: &Live<'a>,
    name: &str,
    usual: impl Serialize,
) -> Step<Live<'a>> {
    runner.part_of("__dict__.setdefault", (name, usual)).await
}

/// `self.__dict__.get(name)`.
pub(super) async fn known_state<'a>(runner: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    runner.make("__dict__.get", [name]).await
}

/// The adapters of the main profile and of the others. An adapter connects a chat app.
pub(super) async fn adapters<'a>(runner: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let mut groups: Vec<_> = runner.child("adapters").await?.into_iter().collect();
    if let Some(profiles) = runner.child("_profile_adapters").await? {
        groups.extend(things(&profiles.part_of("values", ()).await?).await?);
    }
    let mut all = Vec::new();
    for group in groups {
        all.extend(things(&group.part_of("values", ()).await?).await?);
    }
    Ok(all)
}

/// Whether the object has this method. A field that is no function does not count.
pub(super) async fn method<'a>(object: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    let Some(method) = object.child(name).await? else {
        return Ok(None);
    };
    let is_method: bool = object.function("builtins:callable", [&method]).await?;
    Ok(is_method.then_some(method))
}

/// The module that Python has loaded under this name. Its fields are the names in the module.
pub(super) async fn module<'a>(any: &Live<'a>, name: &str) -> Step<Live<'a>> {
    any.other("sys:modules")
        .part_of("__getitem__", [name])
        .await
}

/// `int(seconds)`.
#[expect(clippy::cast_possible_truncation, reason = "a time is a small number")]
pub(super) fn whole(seconds: f64) -> i64 {
    seconds as i64
}

/// `round(number, 1)`.
pub(super) fn one_digit(number: f64) -> f64 {
    format!("{number:.1}").parse().unwrap_or(number)
}

/// The result of a task or of an `async` call that Python has started already, as `await task`.
pub(super) async fn wait_for<'a>(work: &Live<'a>) -> Step<Option<Live<'a>>> {
    work.other("typing:cast").make("", ((), work)).await
}

/// `str(value)`.
pub(super) async fn text_of(any: &Live<'_>, value: &Value) -> Step<String> {
    match to_text(value) {
        Some(text) => Ok(text),
        None => any.function("builtins:str", [value]).await,
    }
}
