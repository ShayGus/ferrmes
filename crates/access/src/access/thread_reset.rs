//! A thread that worked for one turn works for another one later. Then it must not know anything of the first turn. It is
//! `gateway/turn_thread_reset.py` of Hermes.
//!
//! All these things belong to the Python agent, and only to the thread that calls this function.

use serde_json::Value;

use super::ask::Done;
use crate::rules::{Rule, live::Live};

/// The things of a thread. Each one is a module and a name in it.
const THINGS: &str = "gateway.turn_thread_reset:_PER_TURN_THREAD_LOCALS";

pub(super) const RULES: &[Rule] = &[function!(
    "gateway.turn_thread_reset:reset_reused_thread_state",
    &[],
    |call| forget(&Live::name(&call, THINGS))
        .await
        .map(|()| Value::Null)
)];

async fn forget(things: &Live<'_>) -> Done<()> {
    // A module that nobody loaded has nothing.
    let modules = things.other("sys:modules");
    let thread: i64 = things.function("threading:get_ident", ()).await?;
    if let Some(context) = modules.make("get", ["tools.context"]).await? {
        context.run("set_interrupt", (false, thread)).await?;
    }
    if let Some(sudo) = modules.make("get", ["terminal_backends.sudo"]).await? {
        let forget = sudo.run(
            "_sudo_password_cache.pop",
            (format!("thread:{thread}"), Value::Null),
        );
        sudo.hold("_sudo_password_cache_lock", forget).await?;
    }
    for index in 0..things.length().await? {
        let row = things.item(index).await?.unwrap_or_else(|| things.clone());
        let module = modules.make("get", [row.value::<String>(0).await?]).await?;
        let Some(module) = module else {
            continue;
        };
        let name: String = row.value(1).await?;
        if let Some(own) = module.child(&name).await? {
            own.run("__dict__.clear", ()).await?;
        }
    }
    Ok(())
}
