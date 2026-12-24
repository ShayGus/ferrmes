//! `persistence.core.io_guard:MemoryLock`, the lock for the chats in memory. The gateway takes it for almost each step of
//! a chat, so it must not cost two questions to the Python program.
//!
//! The Python class also writes down which code holds the lock. Only the storage reads that, to warn about a write under
//! the lock, and as long as the storage is in Python it looks at the locks of its own threads.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;

const CLASS: &str = "persistence.core.io_guard:MemoryLock";
const METHODS: [&str; 5] = ["acquire", "release", "locked", "__enter__", "__exit__"];

pub static NAMES: Names = &[(
    CLASS,
    Native::Class {
        bases: &[],
        make: |args, world| {
            Box::pin(async move {
                let inner = match args
                    .get(1, "inner")
                    .filter(|inner| !matches!(inner, Val::None))
                {
                    Some(inner) => inner.clone(),
                    None => {
                        world
                            .run(&world.name("threading:Lock")?, Args::default())
                            .await?
                    }
                };
                Ok(Val::object(MemoryLock {
                    name: args.need(0, "name")?.clone(),
                    inner,
                }))
            })
        },
    },
)];

struct MemoryLock {
    name: Val,
    inner: Val,
}

impl Object for MemoryLock {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.clone()),
            "_inner" => Some(self.inner.clone()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        METHODS.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "acquire" | "release" | "locked" => world.call(&self.inner, name, args).await,
                "__enter__" => world.call(&self.inner, "acquire", args).await,
                "__exit__" => world
                    .call(&self.inner, "release", Args::default())
                    .await
                    .map(|_| Val::None),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }

    fn repr(&self) -> Option<String> {
        let (name, inner) = (self.name.to_text(), self.inner.repr());
        Some(format!("<MemoryLock {name} {inner}>"))
    }
}
