//! The gateway without the Python gateway: the functions of Rust work on the objects of the store.

use std::{
    ffi::OsString,
    process::ExitStatus,
    sync::{Arc, OnceLock},
};

use ferrmes_agent::{Agent, launch};
use ferrmes_objects::{CONTEXT_NAMES, Names, Val, World};
use ferrmes_stdlib::environ;
use tokio::runtime::Runtime;

use super::{GatewayProblem, pieces};

/// The store with all functions of Rust.
pub(super) fn world() -> World {
    World::with_rules(names(), pieces::all(), environ::get)
}

fn names() -> impl Iterator<Item = Names> {
    [
        CONTEXT_NAMES,
        ferrmes_agent::NAMES,
        ferrmes_slack::objects::NAMES,
        ferrmes_telegram::live::NAMES,
    ]
    .into_iter()
    .chain(ferrmes_stdlib::NAMES.iter().copied())
    .chain(ferrmes_web_objects::names())
    .chain(ferrmes_discord::objects::NAMES.iter().copied())
    .chain(ferrmes_google_chat::NAMES.iter().copied())
}

/// Runs `hermes` with these arguments. Its Python code starts, and it asks for the gateway when it is ready for it.
pub(super) fn run(
    runtime: &Runtime,
    arguments: Vec<OsString>,
) -> Result<ExitStatus, GatewayProblem> {
    let world = world();
    let agent = Arc::new(Agent::new(move || launch::command(arguments.clone())));
    world.connect(Arc::clone(&agent) as _);
    let end = Arc::new(OnceLock::new());
    let (own, put) = (world.clone(), Arc::clone(&end));
    let work = async move {
        put.set(agent.run_command(&own).await).ok();
        Ok(Val::None)
    };
    world
        .block_on(runtime, work)
        .map_err(GatewayProblem::Loop)?;
    let end = Arc::into_inner(end).and_then(OnceLock::into_inner);
    Ok(end.transpose()?.unwrap_or_default())
}

#[cfg(test)]
mod plugin;
#[cfg(test)]
mod turn;

#[cfg(test)]
mod tests {
    use ferrmes_objects::Args;

    use super::*;

    #[test]
    fn the_functions_of_hermes_work_on_the_objects_of_the_store() {
        let world = world();
        let own = world.clone();
        let result = world.block_on(&Runtime::new().unwrap(), async move {
            let platform = own.look_up("gateway.config:Platform.TELEGRAM").await?;
            let class = own.look_up("gateway.config:HomeChannel").await?;
            let args = Args::default()
                .with("platform", platform)
                .with("chat_id", "5")
                .with("name", "Home");
            let channel = own.run(&class, args).await?;
            let fields = own.call(&channel, "to_dict", Args::default()).await?;
            let same = own.call(&class, "from_dict", Args::new([fields])).await?;
            own.get(&same, "platform.value").await
        });
        assert_eq!(result.unwrap().to_text(), "telegram");
    }
}
