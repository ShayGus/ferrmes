//! Iterators: objects that `next()` takes.

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::any::Generic;

/// Where the next thing of an iterator comes from. `None` is the end.
pub(crate) trait Source: Send + 'static {
    fn next<'a>(&'a mut self, world: &'a World) -> BoxFuture<'a, Result<Option<Val>>>;
}

/// An iterator that is a Rust type.
pub(crate) struct Iterator {
    class: &'static str,
    source: Mutex<Box<dyn Source>>,
}

/// An iterator of a class such as `itertools:chain`.
pub(crate) fn iterator(class: &'static str, source: impl Source) -> Val {
    Val::object(Iterator {
        class,
        source: Mutex::new(Box::new(source)),
    })
}

/// An iterator over things that are known.
pub(crate) fn over(items: Vec<Val>) -> Val {
    iterator("builtins:list_iterator", Known(items.into_iter()))
}

struct Known(std::vec::IntoIter<Val>);

impl Source for Known {
    fn next<'a>(&'a mut self, _: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        let next = self.0.next();
        Box::pin(async { Ok(next) })
    }
}

/// The things of any iterable, one after the other.
pub(crate) struct Any(Val);

impl Any {
    pub(crate) async fn of(value: &Val, world: &World) -> Result<Self> {
        Ok(Self(match value {
            Val::Object(_) => world.call(value, "__iter__", Args::default()).await?,
            value => over(world.items(value).await?),
        }))
    }
}

impl Source for Any {
    fn next<'a>(&'a mut self, world: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async {
            match world.call(&self.0, "__next__", Args::default()).await {
                Ok(value) => Ok(Some(value)),
                Err(error) if error.class() == "builtins:StopIteration" => Ok(None),
                Err(error) => Err(error),
            }
        })
    }
}

impl Object for Iterator {
    fn class(&self) -> &str {
        self.class
    }

    fn has(&self, name: &str) -> bool {
        ["__iter__", "__next__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__iter__" => Ok(Val::Object(self)),
                "__next__" => {
                    let next = self.source.lock().await.next(world).await?;
                    next.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
                }
                _ => {
                    let class = self.class.rsplit(':').next().unwrap_or_default();
                    Err(Error::new(
                        "builtins:AttributeError",
                        format!("'{class}' object has no attribute '{name}'"),
                    ))
                }
            }
        })
    }
}
