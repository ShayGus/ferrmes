//! Work of `async` functions, and the tasks that do it.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use tokio::sync::watch;

use crate::{Args, Error, Object, Result, Val, World, value::lock};

/// The work of an `async` function that nobody waits for yet.
pub(crate) struct Coroutine(Mutex<Option<BoxFuture<'static, Result>>>);

impl Coroutine {
    pub(crate) fn of(work: impl Future<Output = Result> + Send + 'static) -> Val {
        Val::object(Self(Mutex::new(Some(Box::pin(work)))))
    }
}

impl Object for Coroutine {
    fn class(&self) -> &'static str {
        "builtins:coroutine"
    }
}

/// Work in the background.
pub(crate) struct Task {
    result: watch::Receiver<Option<Result>>,
}

impl Task {
    pub(crate) fn start(
        _world: &World,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Val {
        let (done, result) = watch::channel(None);
        tokio::spawn(async move { done.send_replace(Some(work.await)) });
        Val::object(Self { result })
    }
}

impl Object for Task {
    fn class(&self) -> &'static str {
        "asyncio:Task"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "done" => Ok(self.result.borrow().is_some().into()),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// `await value`.
pub(crate) async fn wait(value: Val, world: &World) -> Result {
    if let Some(work) = value.as_object::<Coroutine>() {
        let work = lock(&work.0).take();
        let twice = || {
            Error::new(
                "builtins:RuntimeError",
                "cannot reuse already awaited coroutine",
            )
        };
        return work.ok_or_else(twice)?.await;
    }
    if let Some(task) = value.as_object::<Task>() {
        let mut result = task.result.clone();
        let ended = |_| Error::new("asyncio:CancelledError", "");
        return result
            .wait_for(Option::is_some)
            .await
            .map_err(ended)?
            .clone()
            .unwrap_or(Ok(Val::None));
    }
    if let Val::Object(object) = &value
        && object.has("__await__")
    {
        let work = Arc::clone(object)
            .call("__await__", Args::default(), world)
            .await?;
        return Box::pin(wait(work, world)).await;
    }
    Ok(value)
}
