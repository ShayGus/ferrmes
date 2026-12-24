//! Tasks of the event loop and functions inside functions, as the bot uses them.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Value, json};

use super::HERE;
use crate::{
    commands::step::Step,
    rules::{HermesError, live::Live, values::Truth},
};

/// The object that a step had to give.
pub(super) fn there<'a>(object: Option<Live<'a>>, what: &str) -> Step<Live<'a>> {
    object
        .ok_or_else(|| HermesError::new("builtins:AttributeError", format!("{what} gave nothing")))
}

/// `bool(of.name)`, also for a name that has `None` or that is not there.
pub(super) async fn is_on(of: &Live<'_>, name: &str) -> Step<bool> {
    match of.child(name).await? {
        Some(value) => value.is_true().await,
        None => Ok(false),
    }
}

/// `asyncio.create_task(work)` for the work that [`Live::later`] made.
pub(super) async fn start<'a>(near: &Live<'a>, work: Option<Live<'a>>) -> Step<Live<'a>> {
    let make = near.other(&format!("{HERE}asyncio.create_task"));
    there(make.later("", [work]).await?, "asyncio.create_task")
}

/// Starts a method as a task.
pub(super) async fn start_method<'a>(
    of: &Live<'a>,
    method: &str,
    args: impl Serialize,
) -> Step<Live<'a>> {
    let work = of.later(method, args).await?;
    start(of, work).await
}

pub(super) async fn is_done(task: &Live<'_>) -> Step<bool> {
    Ok(task.call::<Truth>("done", ()).await?.0)
}

/// `await work`.
pub(super) async fn wait(work: &Live<'_>) -> Step<()> {
    let wait = work.other("asyncio:wait_for");
    wait.call::<IgnoredAny>("", (work, None::<()>))
        .await
        .map(drop)
}

/// `except asyncio.CancelledError: pass` for a task that somebody stopped.
pub(super) fn without_cancel(result: Step<()>) -> Step<()> {
    match result {
        Err(error) if error.class_name() == "CancelledError" => Ok(()),
        result => result,
    }
}

/// A function inside a function of the bot. `known` has the names that it takes from there.
pub(super) async fn inner<'a>(
    near: &Live<'a>,
    name: &str,
    known: Value,
    parameters: &[&str],
) -> Step<Live<'a>> {
    there(near.callback(name, known, parameters).await?, name)
}

/// `of.name = value` for each row.
pub(super) async fn set_all(of: &Live<'_>, rows: &[(&str, Value)]) -> Step<()> {
    for (name, value) in rows {
        of.set(name, value).await?;
    }
    Ok(())
}

/// Writes a line with an error and its place in the code, with `exc_info`.
pub(super) async fn log(
    near: &Live<'_>,
    level: &str,
    text: &str,
    error: impl Serialize,
) -> Step<()> {
    let logger = near.other(&format!("{HERE}logger"));
    let named = json!({"exc_info": error});
    logger
        .call_named::<IgnoredAny>(level, ("%s", text), named)
        .await
        .map(drop)
}
