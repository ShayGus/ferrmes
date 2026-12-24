//! Generators and scopes: functions that give values while they work, see `Call::give` of `ferrmes-base`.

use std::{
    mem,
    sync::{Arc, Mutex},
    task::Poll,
    vec,
};

use futures_util::{
    FutureExt,
    future::{BoxFuture, poll_fn},
};

use crate::{
    Args, Error, Object, Result, Val, World, code::Gate, error::ErrorObject, frame::Work,
    task::Coroutine, value::lock,
};

/// A function that works until it gives a value, and goes on when the caller wants the next one.
struct Paused {
    gate: Arc<Gate>,
    work: Mutex<Option<BoxFuture<'static, Result>>>,
    has_begun: Mutex<bool>,
    has_given: Mutex<bool>,
    /// The values of a function that gives them as one list at its end.
    list: Mutex<Option<vec::IntoIter<Val>>>,
}

/// What a function did after it went on.
enum Next {
    Given(Val),
    Ended(Result),
}

impl Paused {
    fn new(work: Work) -> Self {
        let gate = work.gate();
        Self {
            gate,
            work: Mutex::new(Some(Box::pin(work.run()))),
            has_begun: Mutex::default(),
            has_given: Mutex::default(),
            list: Mutex::default(),
        }
    }

    /// Goes on with a value or with an error of the caller.
    async fn go_on(&self, sent: Result) -> Next {
        let Some(mut work) = lock(&self.work).take() else {
            return self.next_of_the_list(sent);
        };
        if mem::replace(&mut *lock(&self.has_begun), true) {
            if let Some(back) = lock(&self.gate.resume).take() {
                back.send(sent).ok();
            }
        } else if let Err(error) = sent {
            return Next::Ended(Err(error));
        }
        let next = poll_fn(|context| match work.poll_unpin(context) {
            Poll::Ready(result) => Poll::Ready(Next::Ended(result)),
            Poll::Pending => lock(&self.gate.given)
                .take()
                .map_or(Poll::Pending, |value| Poll::Ready(Next::Given(value))),
        })
        .await;
        match next {
            Next::Given(value) => {
                *lock(&self.work) = Some(work);
                *lock(&self.has_given) = true;
                Next::Given(value)
            }
            Next::Ended(Ok(Val::List(list))) if !*lock(&self.has_given) => {
                *lock(&self.list) = Some(list.items().clone().into_iter());
                self.next_of_the_list(Ok(Val::None))
            }
            end @ Next::Ended(_) => end,
        }
    }

    fn next_of_the_list(&self, sent: Result) -> Next {
        let mut list = lock(&self.list);
        if let Err(error) = sent {
            *list = None;
            return Next::Ended(Err(error));
        }
        let value = list.as_mut().and_then(Iterator::next);
        value.map_or(Next::Ended(Ok(Val::None)), Next::Given)
    }

    async fn close(&self) -> Result {
        match self
            .go_on(Err(Error::with_args("builtins:GeneratorExit", Vec::new())))
            .await
        {
            Next::Given(_) => Err(Error::new(
                "builtins:RuntimeError",
                "generator ignored GeneratorExit",
            )),
            Next::Ended(Err(error))
                if !["builtins:GeneratorExit", "builtins:StopIteration"]
                    .contains(&error.class()) =>
            {
                Err(error)
            }
            Next::Ended(_) => Ok(Val::None),
        }
    }
}

/// A generator.
pub(crate) struct Steps(Paused);

impl Steps {
    pub(crate) fn new(work: Work) -> Self {
        Self(Paused::new(work))
    }

    pub(crate) async fn next(&self, sent: Result) -> Result<Option<Val>> {
        match self.0.go_on(sent).await {
            Next::Given(value) => Ok(Some(value)),
            Next::Ended(result) => result.map(|_| None),
        }
    }
}

fn sent(args: Args) -> Val {
    args.items.into_iter().next().unwrap_or_default()
}

async fn thrown(args: &Args, world: &World) -> Result {
    let error = args
        .items
        .iter()
        .rev()
        .find(|value| !value.is_none())
        .cloned()
        .unwrap_or_default();
    Err(Error::from_value(&error, world).await?)
}

impl Object for Steps {
    fn class(&self) -> &'static str {
        "builtins:generator"
    }

    fn has(&self, name: &str) -> bool {
        ["__iter__", "__next__", "send", "throw", "close"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let sent = match name {
                "__iter__" => return Ok(Val::Object(self)),
                "close" => return self.0.close().await,
                "__next__" => Ok(Val::None),
                "send" => Ok(sent(args)),
                "throw" => thrown(&args, world).await,
                _ => return Err(Error::no_field(self.class(), name)),
            };
            match self.0.go_on(sent).await {
                Next::Given(value) => Ok(value),
                Next::Ended(Ok(value)) => {
                    let args = if value.is_none() {
                        Vec::new()
                    } else {
                        vec![value.clone()]
                    };
                    Err(Error::with_args("builtins:StopIteration", args).with("value", value))
                }
                Next::Ended(Err(error)) => Err(error),
            }
        })
    }
}

/// An `async` generator.
pub(crate) struct AsyncSteps(Paused);

impl AsyncSteps {
    pub(crate) fn new(work: Work) -> Self {
        Self(Paused::new(work))
    }
}

impl Object for AsyncSteps {
    fn class(&self) -> &'static str {
        "builtins:async_generator"
    }

    fn has(&self, name: &str) -> bool {
        ["__aiter__", "__anext__", "asend", "athrow", "aclose"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let sent = match name {
                "__aiter__" => return Ok(Val::Object(self)),
                "aclose" => return Ok(Coroutine::of(async move { self.0.close().await })),
                "__anext__" => Ok(Val::None),
                "asend" => Ok(sent(args)),
                "athrow" => thrown(&args, world).await,
                _ => return Err(Error::no_field(self.class(), name)),
            };
            Ok(Coroutine::of(async move {
                match self.0.go_on(sent).await {
                    Next::Given(value) => Ok(value),
                    Next::Ended(Ok(_)) => {
                        Err(Error::with_args("builtins:StopAsyncIteration", Vec::new()))
                    }
                    Next::Ended(Err(error)) => Err(error),
                }
            }))
        })
    }
}

/// What a function with `contextlib.contextmanager` gives.
pub(crate) struct Scope {
    paused: Paused,
    is_async: bool,
}

impl Scope {
    pub(crate) fn new(work: Work, is_async: bool) -> Self {
        Self {
            paused: Paused::new(work),
            is_async,
        }
    }

    async fn enter(&self) -> Result {
        match self.paused.go_on(Ok(Val::None)).await {
            Next::Given(value) => Ok(value),
            Next::Ended(Ok(_)) => Err(Error::new(
                "builtins:RuntimeError",
                "generator didn't yield",
            )),
            Next::Ended(Err(error)) => Err(error),
        }
    }

    /// The value is whether the scope takes the error of the work.
    async fn exit(&self, error: Option<Error>) -> Result {
        let sent = error
            .as_ref()
            .map_or(Ok(Val::None), |error| Err(error.clone()));
        match (self.paused.go_on(sent).await, error) {
            (Next::Given(_), _) => {
                Err(Error::new("builtins:RuntimeError", "generator didn't stop"))
            }
            (Next::Ended(Ok(_)), error) => Ok(error.is_some().into()),
            (Next::Ended(Err(other)), Some(error)) if Arc::ptr_eq(&other.0, &error.0) => {
                Ok(false.into())
            }
            (Next::Ended(Err(other)), _) => Err(other),
        }
    }
}

impl Object for Scope {
    fn class(&self) -> &'static str {
        if self.is_async {
            "contextlib:_AsyncGeneratorContextManager"
        } else {
            "contextlib:_GeneratorContextManager"
        }
    }

    fn has(&self, name: &str) -> bool {
        if self.is_async {
            ["__aenter__", "__aexit__"]
        } else {
            ["__enter__", "__exit__"]
        }
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let error = args
                .items
                .get(1)
                .and_then(Val::as_object::<ErrorObject>)
                .map(Error);
            match name {
                "__enter__" => self.enter().await,
                "__exit__" => self.exit(error).await,
                "__aenter__" => Ok(Coroutine::of(async move { self.enter().await })),
                "__aexit__" => Ok(Coroutine::of(async move { self.exit(error).await })),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// An iterator over things that are known already.
pub(crate) struct Items(Mutex<std::vec::IntoIter<Val>>);

impl Items {
    pub(crate) fn of(items: Vec<Val>) -> Val {
        Val::object(Self(Mutex::new(items.into_iter())))
    }

    /// The things that are left.
    pub(crate) fn rest(&self) -> Vec<Val> {
        lock(&self.0).by_ref().collect()
    }
}

impl Object for Items {
    fn class(&self) -> &'static str {
        "builtins:iterator"
    }

    fn has(&self, name: &str) -> bool {
        ["__iter__", "__next__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__iter__" => Ok(Val::Object(self)),
                "__next__" => {
                    let next = lock(&self.0).next();
                    next.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// `iter(function, end)`: the answers of the function, until one of them is `end`.
pub(crate) struct Answers {
    pub(crate) function: Val,
    pub(crate) end: Val,
}

impl Object for Answers {
    fn class(&self) -> &'static str {
        "builtins:callable_iterator"
    }

    fn has(&self, name: &str) -> bool {
        ["__iter__", "__next__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__iter__" => Ok(Val::Object(self)),
                "__next__" => {
                    let args = Args::default();
                    let answer = world.call(&self.function, "__call__", args).await?;
                    if answer.is_equal(&self.end) {
                        return Err(Error::with_args("builtins:StopIteration", Vec::new()));
                    }
                    Ok(answer)
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}
