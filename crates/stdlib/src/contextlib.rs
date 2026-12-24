//! `contextlib`: objects for `with`.

use futures_util::future::BoxFuture;

use ferrmes_objects::Form;

use crate::{prelude::*, sys};

/// What `__exit__` gets: the class, the error and its trace. All are `None` without an error.
fn error_of(args: &Args) -> Option<&Val> {
    args.get(2, "exc").or_else(|| args.get(1, "typ"))
}

/// The arguments of `__exit__` for an error.
pub(crate) fn for_exit(error: Option<&Error>, world: &World) -> Args {
    match error {
        None => Args::new([Val::None, Val::None, Val::None]),
        Some(error) => {
            let class = world.name(error.class()).unwrap_or_default();
            Args::new([class, error.clone().into(), Val::None])
        }
    }
}

/// `suppress(*classes)`: an error of these classes ends at the `with`.
struct Suppress(Vec<Val>);

/// `nullcontext(value)`, which does nothing, and `closing(thing)`, which closes the thing at the end.
struct Simple {
    class: &'static str,
    value: Val,
}

impl Object for Suppress {
    fn class(&self) -> &'static str {
        "contextlib:suppress"
    }
}

impl Object for Simple {
    fn class(&self) -> &str {
        self.class
    }
}

async fn suppressed(args: Args, world: &World) -> Result<bool> {
    let own: Arc<Suppress> = args.me()?;
    let Some(error) = error_of(&args) else {
        return Ok(false);
    };
    let is_instance = world.name("builtins:isinstance")?;
    let classes = Val::tuple(own.0.clone());
    Ok(world
        .run(&is_instance, Args::new([error.clone(), classes]))
        .await?
        .is_true())
}

/// `redirect_stdout(file)`.
struct Redirect {
    name: &'static str,
    target: Val,
    /// The files here and in the Python program, which has its own `sys.stdout`.
    old: Mutex<Vec<(Val, Option<Val>)>>,
}

/// Gives the Python program this file, for the functions that Rust calls there, and gives back the one it had.
async fn redirect_in_python(name: &str, file: &Val, world: &World) -> Result<Option<Val>> {
    let Some(python) = world.python() else {
        return Ok(None);
    };
    let place = format!("sys:{name}");
    let old = python.ask(None, &place, None, Form::Object, world).await?;
    let args = Args::new([name.into(), file.clone()]);
    let put = "sys:__dict__.__setitem__";
    python
        .ask(None, put, Some(args), Form::Value, world)
        .await?;
    Ok(Some(old))
}

impl Object for Redirect {
    fn class(&self) -> &str {
        if self.name == "stdout" {
            "contextlib:redirect_stdout"
        } else {
            "contextlib:redirect_stderr"
        }
    }
}

fn redirect(name: &'static str, args: &Args) -> Val {
    let target = args.given(0, "new_target").cloned().unwrap_or_default();
    Val::object(Redirect {
        name,
        target,
        old: Mutex::default(),
    })
}

async fn begin(args: Args, world: &World) -> Result {
    let own: Arc<Redirect> = args.me()?;
    let old = if own.name == "stdout" {
        sys::output()
    } else {
        sys::errors()
    };
    let in_python = redirect_in_python(own.name, &own.target, world).await?;
    lock(&own.old).push((old, in_python));
    sys::set(own.name, own.target.clone());
    Ok(own.target.clone())
}

async fn end(args: Args, world: &World) -> Result<()> {
    let own: Arc<Redirect> = args.me()?;
    let old = lock(&own.old).pop();
    if let Some((old, in_python)) = old {
        sys::set(own.name, old);
        if let Some(old) = in_python {
            redirect_in_python(own.name, &old, world).await?;
        }
    }
    Ok(())
}

/// What an `ExitStack` does at its end.
enum Step {
    /// `push(exit)`: the function gets the error.
    Exit(Val, &'static str),
    /// `callback(function, ...)`.
    Call(Val, Args),
}

/// `ExitStack` and `AsyncExitStack`.
struct Stack {
    steps: Mutex<Vec<Step>>,
    is_async: bool,
}

const STACK: &[&str] = &[
    "__enter__",
    "__exit__",
    "__aenter__",
    "__aexit__",
    "enter_context",
    "enter_async_context",
    "push",
    "push_async_exit",
    "callback",
    "push_async_callback",
    "pop_all",
    "close",
    "aclose",
];

impl Stack {
    fn new(is_async: bool) -> Self {
        Self {
            steps: Mutex::default(),
            is_async,
        }
    }

    /// Does the steps, the last one first. A step can end the error or raise a new one.
    async fn unwind(&self, args: &Args, world: &World) -> Result<bool> {
        let mut current = match error_of(args) {
            Some(Val::Object(_)) => Some(args.clone()),
            _ => None,
        };
        let had_error = current.is_some();
        let mut raised = None;
        loop {
            let Some(step) = lock(&self.steps).pop() else {
                break;
            };
            let done = match step {
                Step::Call(function, args) => world.run(&function, args).await.map(|_| false),
                Step::Exit(object, name) => {
                    let given = current.as_ref().map_or_else(
                        || for_exit(None, world),
                        |args| Args::new(args.items.iter().skip(1).cloned()),
                    );
                    let answer =
                        async { world.wait(world.call(&object, name, given).await?).await };
                    answer.await.map(|answer| answer.is_true())
                }
            };
            match done {
                Ok(true) if current.is_some() => {
                    current = None;
                    raised = None;
                }
                Ok(_) => {}
                Err(error) => {
                    let mut given = for_exit(Some(&error), world);
                    given.items.insert(0, Val::None);
                    current = Some(given);
                    raised = Some(error);
                }
            }
        }
        match raised {
            Some(error) => Err(error),
            None => Ok(had_error && current.is_none()),
        }
    }

    async fn enter(&self, context: &Val, names: [&'static str; 2], world: &World) -> Result {
        let value = world.call(context, names[0], Args::default()).await;
        let value = value.map_err(|error| {
            if error.class() != "builtins:AttributeError" {
                return error;
            }
            let class = crate::arguments::class_name(context);
            let kind = if names[0] == "__enter__" {
                ""
            } else {
                "asynchronous "
            };
            type_error(format!(
                "'{class}' object does not support the {kind}context manager protocol"
            ))
        })?;
        let value = world.wait(value).await?;
        lock(&self.steps).push(Step::Exit(context.clone(), names[1]));
        Ok(value)
    }
}

impl Object for Stack {
    fn class(&self) -> &'static str {
        if self.is_async {
            "contextlib:AsyncExitStack"
        } else {
            "contextlib:ExitStack"
        }
    }

    fn has(&self, name: &str) -> bool {
        STACK.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "__enter__" => Val::Object(self),
                "__aenter__" => world.later(async move { Ok(Val::Object(self)) }),
                "__exit__" | "close" => {
                    args.items.insert(0, Val::None);
                    let is_over = self.unwind(&args, world).await?;
                    if name == "close" {
                        Val::None
                    } else {
                        is_over.into()
                    }
                }
                "__aexit__" | "aclose" => {
                    args.items.insert(0, Val::None);
                    let (clone, is_close) = (world.clone(), name == "aclose");
                    world.later(async move {
                        let is_over = self.unwind(&args, &clone).await?;
                        Ok(if is_close { Val::None } else { is_over.into() })
                    })
                }
                "enter_context" => {
                    self.enter(args.need(0, "cm")?, ["__enter__", "__exit__"], world)
                        .await?
                }
                "enter_async_context" => {
                    let (context, clone) = (args.need(0, "cm")?.clone(), world.clone());
                    world.later(async move {
                        self.enter(&context, ["__aenter__", "__aexit__"], &clone)
                            .await
                    })
                }
                "push" | "push_async_exit" => {
                    let exit = args.need(0, "exit")?.clone();
                    let method = if name == "push" {
                        "__exit__"
                    } else {
                        "__aexit__"
                    };
                    let has_method = matches!(&exit, Val::Object(object) if object.has(method));
                    let method = if has_method { method } else { "__call__" };
                    lock(&self.steps).push(Step::Exit(exit.clone(), method));
                    exit
                }
                "callback" | "push_async_callback" => {
                    if args.items.is_empty() {
                        return Err(type_error(
                            "callback() missing 1 required positional argument: 'callback'",
                        ));
                    }
                    let function = args.items.remove(0);
                    lock(&self.steps).push(Step::Call(function.clone(), args));
                    function
                }
                "pop_all" => {
                    let steps = std::mem::take(&mut *lock(&self.steps));
                    Val::object(Self {
                        steps: Mutex::new(steps),
                        is_async: self.is_async,
                    })
                }
                _ => {
                    let text = format!("'ExitStack' object has no attribute '{name}'");
                    return Err(Error::new("builtins:AttributeError", text));
                }
            })
        })
    }
}

fn simple(class: &'static str, args: &Args) -> Val {
    Val::object(Simple {
        class,
        value: args
            .given(0, "enter_result")
            .or(args.items.first())
            .cloned()
            .unwrap_or_default(),
    })
}

fn value_of(args: &Args) -> Result<Val> {
    Ok(args.me::<Simple>()?.value.clone())
}

pub(crate) static NAMES: Names = &[
    (
        "contextlib:nullcontext",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|args: &Args| Ok(simple("contextlib:nullcontext", args)))
        ),
    ),
    ("contextlib:nullcontext.__enter__", quick!(value_of)),
    ("contextlib:nullcontext.__exit__", quick!(|_: &Args| Ok(()))),
    (
        "contextlib:nullcontext.__aenter__",
        later!(async |args: Args, _: World| value_of(&args)),
    ),
    (
        "contextlib:nullcontext.__aexit__",
        later!(async |_: Args, _: World| Ok::<_, Error>(())),
    ),
    (
        "contextlib:closing",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|args: &Args| Ok(simple("contextlib:closing", args)))
        ),
    ),
    ("contextlib:closing.__enter__", quick!(value_of)),
    (
        "contextlib:closing.__exit__",
        calls!(async |args: Args, world: &World| {
            world
                .call(&value_of(&args)?, "close", Args::default())
                .await
                .map(drop)
        }),
    ),
    (
        "contextlib:suppress",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|args: &Args| Ok(Val::object(Suppress(args.items.clone()))))
        ),
    ),
    ("contextlib:suppress.__enter__", quick!(|_: &Args| Ok(()))),
    ("contextlib:suppress.__exit__", calls!(suppressed)),
    (
        "contextlib:redirect_stdout",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|args: &Args| Ok::<_, Error>(redirect("stdout", args)))
        ),
    ),
    ("contextlib:redirect_stdout.__enter__", calls!(begin)),
    ("contextlib:redirect_stdout.__exit__", calls!(end)),
    (
        "contextlib:redirect_stderr",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|args: &Args| Ok::<_, Error>(redirect("stderr", args)))
        ),
    ),
    ("contextlib:redirect_stderr.__enter__", calls!(begin)),
    ("contextlib:redirect_stderr.__exit__", calls!(end)),
    (
        "contextlib:ExitStack",
        class!(
            &["contextlib:AbstractContextManager"],
            quickly!(|_: &Args| Ok(Val::object(Stack::new(false))))
        ),
    ),
    (
        "contextlib:AsyncExitStack",
        class!(
            &["contextlib:AbstractAsyncContextManager"],
            quickly!(|_: &Args| Ok(Val::object(Stack::new(true))))
        ),
    ),
    (
        "contextlib:AbstractContextManager",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(type_error(
                "Can't instantiate abstract class AbstractContextManager"
            )))
        ),
    ),
    (
        "contextlib:AbstractAsyncContextManager",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(type_error(
                "Can't instantiate abstract class AbstractAsyncContextManager"
            )))
        ),
    ),
];
