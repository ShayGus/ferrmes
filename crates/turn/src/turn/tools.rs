//! Short ways to use the objects of Python in a turn.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        Call, HermesError,
        live::Live,
        values::{Object, Tuple, is_true, to_text},
    },
};

pub use crate::busy::inside;

/// The error of a task that somebody cancelled.
pub const CANCELLED: &str = "asyncio.exceptions:CancelledError";

/// `getattr(object, name, None)` for each name, with one look at Python.
pub async fn attributes<const N: usize>(of: &Live<'_>, names: [&str; N]) -> Done<[Value; N]> {
    let [object, nothing] =
        [json!(of), Value::Null].map(|value| made("itertools:repeat", &[value]));
    let read = (
        Object::name("builtins:getattr"),
        object,
        names.to_vec(),
        nothing,
    );
    let all = made("builtins:map", &read);
    let values: Vec<Value> = of.function("builtins:list", [all]).await?;
    values.try_into().map_err(|_| {
        HermesError::new(
            "builtins:RuntimeError",
            "Python gave another number of values",
        )
    })
}

/// `setattr(object, name, value)` for each row, with one look at Python.
pub async fn set_all(of: &Live<'_>, rows: &[(&str, Value)]) -> Done<()> {
    let (fields, values): (Vec<_>, Vec<_>) = rows.iter().cloned().unzip();
    let object = made("itertools:repeat", &[of]);
    let write = (Object::name("builtins:setattr"), object, fields, values);
    let all = made("builtins:map", &write);
    of.function::<Vec<Value>>("builtins:list", [all])
        .await
        .map(drop)
}

/// `setattr(object.path, name, value)` for each row, with one look at Python.
pub async fn set_in(of: &Live<'_>, path: &str, rows: &[(&str, Value)]) -> Done<()> {
    let (fields, values): (Vec<_>, Vec<_>) = rows.iter().cloned().unzip();
    let object = made("itertools:repeat", &[inside(of, path)]);
    let write = (Object::name("builtins:setattr"), object, fields, values);
    let all = made("builtins:map", &write);
    of.function::<Vec<Value>>("builtins:list", [all])
        .await
        .map(drop)
}

/// Calls a method, or with an empty name the object itself, for what it does and not for its value.
pub async fn tell(of: &Live<'_>, method: &str, args: impl Serialize) -> Done<()> {
    of.call::<()>(method, args).await
}

/// `str(value or "")`, for a line of the log or for a comparison.
pub fn or_nothing(value: &Value) -> String {
    Some(value)
        .filter(|value| is_true(value))
        .map_or_default(str_of)
}

/// `str(value or "").strip().lower()`.
pub fn plain_name(value: &Value) -> String {
    let name = Some(value).filter(|value| is_true(value)).and_then(to_text);
    strip(&name.unwrap_or_default()).to_lowercase()
}

/// The value, if Python takes it for true.
pub fn some(value: &Value) -> Option<&Value> {
    Some(value).filter(|value| is_true(value))
}

/// `await asyncio.to_thread(object.method, args)`.
pub async fn in_worker<T: DeserializeOwned>(
    of: &Live<'_>,
    method: &str,
    args: impl Serialize,
) -> Done<T> {
    in_worker_named(of, method, args, json!({})).await
}

pub async fn in_worker_named<T: DeserializeOwned>(
    of: &Live<'_>,
    method: &str,
    args: impl Serialize,
    named: Value,
) -> Done<T> {
    let mut all = vec![json!(of.part(method).await?)];
    if let Value::Array(args) = json!(args) {
        all.extend(args);
    }
    let thread = of.other("asyncio:to_thread");
    thread.call_named("", all, named).await
}

/// A step that may fail. An error of it only gives a line of the log.
pub fn or_log<T>(result: Done<T>, line: &str) -> Done<Option<T>> {
    let result = except(result)?;
    if result.is_err() {
        tracing::debug!("{line}");
    }
    Ok(result.ok())
}

/// `with suppress(Exception):`.
pub fn quiet<T>(result: Done<T>) -> Done<Option<T>> {
    Ok(except(result)?.ok())
}

/// `await task`.
pub async fn wait_for(task: &Live<'_>) -> Done<()> {
    let wait = "asyncio:wait_for";
    task.function::<()>(wait, (task, Value::Null)).await
}

/// `asyncio.create_task(object.method(args))`.
pub async fn spawn<'a>(of: &Live<'a>, method: &str, args: impl Serialize) -> Done<Live<'a>> {
    let work = of.later(method, args).await?;
    let task = of.other("asyncio:create_task").later("", [work]).await?;
    must(task)
}

/// Starts a thread that ends with the program. It has the settings of this moment, as `copy_context().run` gives them.
pub async fn in_new_thread(
    near: &Live<'_>,
    work: impl Serialize,
    args: Vec<Value>,
    named: Value,
    name: &str,
) -> Done<()> {
    let context = made("contextvars:copy_context", &NONE);
    let enter = made("builtins:getattr", &(context, "run"));
    let args = [json!(work)].into_iter().chain(args);
    let thread = json!({
        "target": enter,
        "args": Tuple { items: args.collect::<Vec<_>>() },
        "kwargs": named,
        "name": name,
        "daemon": true,
    });
    let new = near.other("threading:Thread");
    let thread = new.part_of_named("", (), thread).await?;
    tell(&thread, "start", ()).await
}

/// `await asyncio.sleep(seconds)`.
pub async fn sleep(near: &Live<'_>, seconds: impl Serialize) -> Done<()> {
    near.function::<()>("asyncio:sleep", [seconds]).await
}

/// Whether the value is a dictionary.
pub async fn is_dict(value: &Live<'_>) -> Done<bool> {
    let class = Object::name("builtins:dict");
    value.function("builtins:isinstance", (value, class)).await
}

/// The values of an argument such as `**values`, to give them to another function in the same way.
pub async fn all_of(call: &Call, name: &str) -> Done<Dictionary> {
    let all = Live::argument(call, name);
    let keys: Vec<Value> = all.function("builtins:list", [&all]).await?;
    let mut named = Dictionary::default();
    for key in keys {
        let value = made("operator:getitem", &(&all, &key));
        named.set(key, value);
    }
    Ok(named)
}

/// The values of an argument such as `*values`, to give them to another function in the same order. Some can be `None`.
pub async fn each_of(values: &Live<'_>) -> Done<Vec<Value>> {
    let count: usize = values.call("__len__", ()).await?;
    let one = |place| made("operator:getitem", &(values, place));
    Ok((0..count).map(one).collect())
}
