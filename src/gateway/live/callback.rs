//! `Callback` of `rules.py`: a function that Rust gives to the agent. It puts its arguments into a queue, from any
//! thread, and Rust reads `(name, arguments, arguments with a name)` there.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;

pub(super) const NAMES: Names = &[(
    "ferrmes_rules:Callback",
    Native::Function(|args, _| {
        Box::pin(async move {
            Ok(Val::object(Callback {
                queue: args.need(0, "queue")?.clone(),
                name: args.need(1, "name")?.clone(),
            }))
        })
    }),
)];

struct Callback {
    queue: Val,
    name: Val,
}

impl Object for Callback {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "__qualname__").then(|| self.name.clone())
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(Error::no_field(self.class(), name));
            }
            let named: Val = args.named.into_iter().collect();
            let part = Val::tuple([self.name.clone(), Val::tuple(args.items), named]);
            world
                .call(&self.queue, "put_nowait", Args::new([part]))
                .await
        })
    }
}
