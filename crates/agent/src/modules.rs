//! `sys.modules`: the modules that somebody loaded. All modules of the gateway are in the store. The others are in the
//! Python program, and without the program nobody loaded them.
//!
//! Some of them keep something for each thread. A thread that takes the next turn clears that in Python.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;

/// Looks for a module in the Python program.
const FIND: &str = "ferrmes_agent:loaded_module";

/// Clears what the agent keeps for the thread that asks.
const FORGET: &str = "ferrmes_agent:forget_turn";

/// What needs no Python program. Without the program, the answer is `None`.
pub(crate) const OPTIONAL: [&str; 2] = [FIND, FORGET];

pub static NAMES: Names = &[
    ("sys:modules", Native::Value(|| Val::object(Modules))),
    (
        "gateway.turn_thread_reset:reset_reused_thread_state",
        Native::Function(|args, world| {
            Box::pin(async move { world.run(&world.function(FORGET), args).await })
        }),
    ),
];

struct Modules;

impl Modules {
    /// The module, when somebody loaded it.
    async fn find(name: &Val, world: &World) -> Result<Option<Val>> {
        let module = match name {
            Val::Text(name) if is_in_store(name) => world.look_up(name).await?,
            _ => {
                world
                    .run(&world.function(FIND), Args::new([name.clone()]))
                    .await?
            }
        };
        Ok(Some(module).filter(|module| !matches!(module, Val::None)))
    }
}

/// Whether the store has this module of the gateway.
fn is_in_store(name: &str) -> bool {
    let package = name.split('.').next().unwrap_or_default();
    ["gateway", "tui_gateway"].contains(&package) || name.starts_with("plugins.platforms.")
}

impl Object for Modules {
    fn class(&self) -> &'static str {
        "builtins:dict"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !["get", "__contains__", "__getitem__"].contains(&name) {
                let whole = world.function(&format!("sys:modules.{name}"));
                return world.run(&whole, args).await;
            }
            let module = args.items.first().cloned().unwrap_or_default();
            let found = Self::find(&module, world).await?;
            match name {
                "get" => Ok(found
                    .or_else(|| args.items.get(1).cloned())
                    .unwrap_or_default()),
                "__contains__" => Ok(found.is_some().into()),
                // "__getitem__"
                _ => found.ok_or_else(|| Error::new("builtins:KeyError", module)),
            }
        })
    }
}
