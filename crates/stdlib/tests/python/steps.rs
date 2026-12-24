//! Functions of a piece with `yield`, and `contextlib.contextmanager` around them.

use std::{
    future::poll_fn,
    pin::Pin,
    sync::{Arc, Mutex},
    task::Poll,
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

/// The name for the gate of the function that runs now.
pub(super) const GATE: &str = "the gate now";

pub(super) const NAMES: Names = &[
    (
        "contextlib:contextmanager",
        Native::Function(|args, _| wrap(args, false)),
    ),
    (
        "contextlib:asynccontextmanager",
        Native::Function(|args, _| wrap(args, true)),
    ),
];

/// Where a function gives a value and waits for the answer.
#[derive(Default)]
pub(super) struct Gate {
    given: Mutex<Option<Val>>,
    answer: Mutex<Option<Result>>,
}

impl Object for Gate {
    fn class(&self) -> &'static str {
        "test:Gate"
    }
}

impl Gate {
    /// `yield value`.
    pub(super) async fn give(&self, value: Val) -> Result {
        *self.given.lock().unwrap() = Some(value);
        poll_fn(|_| match self.answer.lock().unwrap().take() {
            Some(answer) => Poll::Ready(answer),
            None => Poll::Pending,
        })
        .await
    }
}

/// Whether these lines have a `yield` of their own.
pub(super) fn has_yield(tree: &Value) -> bool {
    match tree {
        Value::Array(all) => all.iter().any(has_yield),
        Value::Object(all) => match tree["_"].as_str() {
            Some("Yield" | "YieldFrom") => true,
            Some("FunctionDef" | "AsyncFunctionDef" | "Lambda" | "ClassDef") => false,
            _ => all.values().any(has_yield),
        },
        _ => false,
    }
}

/// A function that works until its next `yield`.
pub(super) struct Steps {
    gate: Arc<Gate>,
    work: Mutex<Option<BoxFuture<'static, Result>>>,
    has_begun: Mutex<bool>,
}

impl Steps {
    pub(super) fn new(gate: Arc<Gate>, work: BoxFuture<'static, Result>) -> Self {
        Self {
            gate,
            work: Mutex::new(Some(work)),
            has_begun: Mutex::default(),
        }
    }

    /// Goes on up to the next `yield`. `None` means the end.
    async fn go_on(&self, sent: Result) -> Result<Option<Val>> {
        let Some(mut work) = self.work.lock().unwrap().take() else {
            return Ok(None);
        };
        if std::mem::replace(&mut *self.has_begun.lock().unwrap(), true) {
            *self.gate.answer.lock().unwrap() = Some(sent);
        }
        let next = poll_fn(|context| match Pin::new(&mut work).poll(context) {
            Poll::Ready(end) => Poll::Ready(end.map(|_| None)),
            Poll::Pending => match self.gate.given.lock().unwrap().take() {
                Some(value) => Poll::Ready(Ok(Some(value))),
                None => Poll::Pending,
            },
        })
        .await?;
        if next.is_some() {
            *self.work.lock().unwrap() = Some(work);
        }
        Ok(next)
    }

    async fn next(&self, sent: Result, end: &str) -> Result {
        self.go_on(sent)
            .await?
            .ok_or_else(|| Error::with_args(end, Vec::new()))
    }
}

impl Object for Steps {
    fn class(&self) -> &'static str {
        "types:GeneratorType"
    }

    fn has(&self, name: &str) -> bool {
        matches!(
            name,
            "__iter__" | "__next__" | "__aiter__" | "__anext__" | "send" | "throw" | "close"
        )
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let first = args.items.first().cloned().unwrap_or_default();
            match name {
                "__iter__" | "__aiter__" => Ok(Val::Object(self)),
                "__next__" => self.next(Ok(Val::None), "builtins:StopIteration").await,
                "send" => self.next(Ok(first), "builtins:StopIteration").await,
                "throw" => {
                    let error = Error::from_value(&first, world).await?;
                    self.next(Err(error), "builtins:StopIteration").await
                }
                "__anext__" => Ok(world.later(async move {
                    self.next(Ok(Val::None), "builtins:StopAsyncIteration")
                        .await
                })),
                "close" => {
                    self.work.lock().unwrap().take();
                    Ok(Val::None)
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

fn wrap<'a>(args: Args, is_async: bool) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        let function = args.need(0, "func")?.clone();
        Ok(Val::object(Scoped { function, is_async }))
    })
}

/// The function that `contextmanager` gives.
struct Scoped {
    function: Val,
    is_async: bool,
}

impl Object for Scoped {
    fn class(&self) -> &'static str {
        "types:FunctionType"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let steps = world.call(&self.function, "__call__", args).await?;
            let steps = steps.as_object::<Steps>().ok_or_else(|| {
                Error::new(
                    "builtins:TypeError",
                    "the function of contextmanager has no yield",
                )
            })?;
            let is_async = self.is_async;
            Ok(Val::object(Entered { steps, is_async }))
        })
    }
}

struct Entered {
    steps: Arc<Steps>,
    is_async: bool,
}

impl Object for Entered {
    fn class(&self) -> &'static str {
        "contextlib:_GeneratorContextManager"
    }

    fn has(&self, name: &str) -> bool {
        let names = if self.is_async {
            ["__aenter__", "__aexit__"]
        } else {
            ["__enter__", "__exit__"]
        };
        names.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let is_start = name.ends_with("enter__");
        let is_async = self.is_async;
        let work = async move {
            if is_start {
                return self
                    .steps
                    .next(Ok(Val::None), "builtins:RuntimeError")
                    .await;
            }
            let error = args.items.get(1).and_then(Error::of);
            let is_error = error.is_some();
            self.steps.go_on(error.map_or(Ok(Val::None), Err)).await?;
            Ok(is_error.into())
        };
        Box::pin(async move {
            if is_async {
                Ok(world.later(work))
            } else {
                work.await
            }
        })
    }
}
