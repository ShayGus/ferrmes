//! Short forms of an entry in a list of names. The work is a normal Rust function with [`Args`], and its answer is
//! anything that becomes a [`Val`]. The first argument of a method is its object.

use std::{fmt, sync::Arc};

use ferrmes_objects::{Context, Error, Result};
use tokio::task;

/// A function that is ready at once.
macro_rules! quick {
    ($work:expr) => {
        ferrmes_objects::Native::Function($crate::forms::quickly!($work))
    };
}

/// The work of [`quick`], for the constructor of a class too.
macro_rules! quickly {
    ($work:expr) => {
        |args, _| {
            let work = $work;
            let done: ferrmes_objects::Result = work(&args).map(ferrmes_objects::Val::from);
            Box::pin(std::future::ready(done))
        }
    };
}

/// A function that can block, for example with a file. It runs on a thread of its own, and the caller waits for it.
macro_rules! slow {
    ($work:expr) => {
        ferrmes_objects::Native::Function($crate::forms::slowly!($work))
    };
}

macro_rules! slowly {
    ($work:expr) => {
        |args, _| {
            Box::pin($crate::forms::apart(move || {
                let work = $work;
                work(&args).map(ferrmes_objects::Val::from)
            }))
        }
    };
}

/// A function that calls other functions of Hermes.
macro_rules! calls {
    ($work:expr) => {
        ferrmes_objects::Native::Function($crate::forms::calling!($work))
    };
}

macro_rules! calling {
    ($work:expr) => {
        |args, world| {
            let work = $work;
            Box::pin(async move { work(args, world).await.map(ferrmes_objects::Val::from) })
        }
    };
}

/// An `async` function. It gives its work at once, and the work begins when somebody waits for it.
macro_rules! later {
    ($work:expr) => {
        ferrmes_objects::Native::Function(|args, world| {
            let work = $work;
            let work = work(args, world.clone());
            let work = world.later(async move { work.await.map(ferrmes_objects::Val::from) });
            Box::pin(std::future::ready(Ok(work)))
        })
    };
}

/// A class with the classes that it comes from.
macro_rules! class {
    ($bases:expr, $make:expr) => {
        ferrmes_objects::Native::Class {
            bases: $bases,
            make: $make,
        }
    };
}

/// A value that never changes.
macro_rules! value {
    ($value:expr) => {
        ferrmes_objects::Native::Value(|| ferrmes_objects::Val::from($value))
    };
}

pub(crate) use {calling, calls, class, later, quick, quickly, slow, slowly, value};

/// Does work that blocks on a thread for it, with the values of the task that asks.
pub(crate) async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let context = Context::current();
    task::spawn_blocking(move || context.sync_scope(work))
        .await
        .unwrap_or_else(|error| Err(Error::new("builtins:RuntimeError", error.to_string())))
}

/// `<class name at 0x7f...>` and the like need the place of an object.
pub(crate) fn place<T: ?Sized>(object: &Arc<T>) -> impl fmt::Display {
    let place = Arc::as_ptr(object).cast::<()>().addr();
    format!("{place:#x}")
}
