//! Tasks of the event loop, as the adapter keeps them in its fields.

use serde_json::{Value, json};

use super::{ADAPTER, Done};
use crate::gateway::rules::{HermesError, live::Live, macros::for_python, values::Truth};

/// `asyncio.get_running_loop()`.
pub(super) async fn event_loop<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    near.other("asyncio:get_running_loop").part_of("", ()).await
}

/// Starts an `async` function that [`Live::later`] made.
pub(super) async fn start<'a>(near: &Live<'a>, work: Option<Live<'a>>) -> Done<Live<'a>> {
    start_named(near, work, json!({})).await
}

/// The same with the name of the task.
pub(super) async fn start_named<'a>(
    near: &Live<'a>,
    work: Option<Live<'a>>,
    named: Value,
) -> Done<Live<'a>> {
    let work = work.ok_or_else(for_python)?;
    let task = event_loop(near)
        .await?
        .later_named("create_task", [work], named)
        .await?;
    task.ok_or_else(|| HermesError::new("builtins:RuntimeError", "the task did not start"))
}

/// Keeps a task of the adapter until its end. Python can throw a task away that nothing holds.
pub(super) async fn keep(adapter: &Live<'_>, task: &Live<'_>) -> Done<()> {
    adapter.call::<()>("_background_tasks.add", [task]).await?;
    let forget = adapter.part("_background_tasks.discard").await?;
    task.call("add_done_callback", [forget]).await
}

pub(super) async fn is_running(task: Option<&Live<'_>>) -> Done<bool> {
    match task {
        Some(task) => Ok(!task.call::<Truth>("done", ()).await?.0),
        None => Ok(false),
    }
}

/// Stops the task in a field, and does not wait for its end.
pub(super) async fn cancel_in(adapter: &Live<'_>, field: &str) -> Done<()> {
    let task = adapter.child(field).await?;
    if is_running(task.as_ref()).await?
        && let Some(task) = task
    {
        task.call::<()>("cancel", ()).await?;
    }
    Ok(())
}

/// Whether the task in a field is the one that works now.
pub(super) async fn is_this_task(adapter: &Live<'_>, field: &str) -> Done<bool> {
    let this = adapter.other("asyncio:current_task").later("", ()).await?;
    match (adapter.child(field).await?, this) {
        (Some(task), Some(this)) => task.same(&this).await,
        _ => Ok(false),
    }
}

/// Waits for some work of the library. After the limit of time it goes on without it, also when the work does not
/// stop. `limit` is a name of the adapter module.
pub(super) async fn with_limit<'a>(
    near: &Live<'a>,
    work: Option<Live<'a>>,
    limit: &str,
    more: Value,
) -> Done<Option<Live<'a>>> {
    let mut named = json!({"timeout": crate::gateway::rules::values::Object::name(&format!("{ADAPTER}:{limit}"))});
    if let (Some(named), Value::Object(more)) = (named.as_object_mut(), more) {
        named.extend(more);
    }
    near.other(&format!("{ADAPTER}:_await_with_thread_deadline"))
        .make_named("", [work], named)
        .await
}
