//! Short ways to call a function of Python by its name.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::gateway::rules::{HermesError, live::Live, values::Tuple};

pub(in crate::gateway) type Done<T> = Result<T, HermesError>;

/// Takes the errors that `except Exception` takes. A cancel goes on.
pub(in crate::gateway) fn except<T>(result: Done<T>) -> Done<Done<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}

/// Whether `except classes:` takes the error, such as `builtins:ValueError`.
pub(in crate::gateway) async fn is_a(
    near: &Live<'_>,
    error: &HermesError,
    classes: &[&str],
) -> Done<bool> {
    if classes.iter().any(|class| error.is(class)) {
        return Ok(true);
    }
    let items: Vec<_> = classes.iter().map(|class| near.other(class)).collect();
    near.function("builtins:isinstance", (error, Tuple { items }))
        .await
}

/// The value of a function, such as `os:getenv`. `args` is a list.
pub(in crate::gateway) async fn ask<T: DeserializeOwned>(
    near: &Live<'_>,
    name: &str,
    args: Value,
) -> Done<T> {
    near.other(name).call("", args).await
}

/// The same for a function that makes an object. The object stays in Python.
pub(in crate::gateway) async fn make<'a>(
    near: &Live<'a>,
    name: &str,
    args: Value,
) -> Done<Option<Live<'a>>> {
    near.other(name).make("", args).await
}

/// An object that must be there. Python has the same error for `None`.
pub(in crate::gateway) fn must(object: Option<Live<'_>>) -> Done<Live<'_>> {
    let error = || {
        HermesError::new(
            "builtins:TypeError",
            "'NoneType' object is not subscriptable",
        )
    };
    object.ok_or_else(error)
}

/// The things of a list, a tuple or another collection, as objects.
pub(in crate::gateway) async fn things<'a>(
    near: &Live<'a>,
    collection: Value,
) -> Done<Vec<Live<'a>>> {
    let mut things = Vec::new();
    if let Some(list) = make(near, "builtins:list", json!([collection])).await? {
        for index in 0..list.length().await? {
            things.extend(list.item(index).await?);
        }
    }
    Ok(things)
}

/// The names of the class of an object and of the classes behind it.
pub(in crate::gateway) async fn classes(near: &Live<'_>, object: &Value) -> Done<Vec<String>> {
    let class = make(near, "builtins:type", json!([object])).await?;
    let mut names = Vec::new();
    if let Some(class) = class {
        for class in things(near, json!(class.child("__mro__").await?)).await? {
            names.push(class.field("__name__").await?);
        }
    }
    Ok(names)
}

/// Gives a name of a module another value.
pub(in crate::gateway) async fn set_name(near: &Live<'_>, name: &str, value: &Value) -> Done<()> {
    let (module, name) = name.split_once(':').unwrap_or((name, ""));
    let names = near.other(&format!("{module}:__dict__"));
    let args = json!([name, value]);
    names.call::<Value>("__setitem__", args).await.map(drop)
}

/// A variable of the environment of the program.
pub(in crate::gateway) async fn variable(near: &Live<'_>, name: &str) -> Done<Option<String>> {
    ask(near, "os:getenv", json!([name])).await
}

/// Gives a variable a value, or removes it.
pub(in crate::gateway) async fn set_variable(
    near: &Live<'_>,
    name: &str,
    value: Option<&str>,
) -> Done<()> {
    let all = near.other("os:environ");
    let (method, args) = match value {
        Some(value) => ("__setitem__", json!([name, value])),
        None => ("pop", json!([name, null])),
    };
    all.call::<Value>(method, args).await.map(drop)
}
