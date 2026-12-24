//! The gateway without the Python gateway: the functions of Rust work on the objects of the store.

use std::{
    ffi::OsString,
    process::ExitStatus,
    sync::{Arc, OnceLock},
};

use ferrmes_agent::{Agent, Outcome, Wanted, launch};
use ferrmes_objects::{Args, CONTEXT_NAMES, Error, Names, Val, World};
use ferrmes_stdlib::{atexit, environ};
use tokio::runtime::Runtime;

use super::{GatewayProblem, pieces};

/// The store with all functions of Rust.
pub(super) fn world() -> World {
    World::with_rules(names(), pieces::with_helpers(), environ::get)
}

fn names() -> impl Iterator<Item = Names> {
    [
        CONTEXT_NAMES,
        hermes::NAMES,
        ferrmes_contracts::NAMES,
        ferrmes_email::NAMES,
        ferrmes_slack::objects::NAMES,
        ferrmes_telegram::live::NAMES,
    ]
    .into_iter()
    .chain(ferrmes_agent::NAMES.iter().copied())
    .chain(ferrmes_background::NAMES.iter().copied().flatten().copied())
    .chain(ferrmes_boards::NAMES.iter().copied().flatten().copied())
    .chain(ferrmes_stdlib::NAMES.iter().copied())
    .chain(ferrmes_storage::names())
    .chain(ferrmes_talk::NAMES.iter().copied())
    .chain(ferrmes_web_objects::names())
    .chain(ferrmes_discord::objects::NAMES.iter().copied())
    .chain(ferrmes_google_chat::NAMES.iter().copied())
    .chain(ferrmes_matrix::NAMES.iter().copied())
    .chain(ferrmes_teams::NAMES.iter().copied())
    .chain(ferrmes_shared::names())
}

/// Runs `hermes` with these arguments. Its Python code starts, and it asks for the gateway when it is ready for it. Then
/// the gateway runs alone, up to the first question for the agent.
pub(super) fn run(
    runtime: &Runtime,
    arguments: Vec<OsString>,
) -> Result<ExitStatus, GatewayProblem> {
    match run_command(runtime, arguments.clone())? {
        Outcome::Ended(status) => hermes::or_own_gateway(status, arguments),
        Outcome::Wanted(wanted) => {
            run_gateway(runtime, arguments, wanted).map_err(GatewayProblem::Loop)?;
            Ok(ExitStatus::default())
        }
    }
}

fn run_command(runtime: &Runtime, arguments: Vec<OsString>) -> Result<Outcome, GatewayProblem> {
    let world = world();
    let agent = Arc::new(Agent::new(move || launch::command(arguments.clone())));
    world.connect(Arc::clone(&agent) as _);
    let end = Arc::new(OnceLock::new());
    let (own, put) = (world.clone(), Arc::clone(&end));
    let work = async move {
        let end = agent.run_command(&own).await;
        // A gateway with plugins in Python ran here.
        if matches!(end, Ok(Outcome::Ended(_))) {
            atexit::run(&own).await?;
        }
        put.set(end).ok();
        Ok(Val::None)
    };
    world
        .block_on(runtime, work)
        .map_err(GatewayProblem::Loop)?;
    let end = Arc::into_inner(end).and_then(OnceLock::into_inner);
    Ok(end
        .transpose()?
        .unwrap_or_else(|| Outcome::Ended(ExitStatus::default())))
}

/// Does what `run_gateway` of `hermes_cli/gateway.py` does with the gateway. The last step ends the process.
fn run_gateway(runtime: &Runtime, arguments: Vec<OsString>, wanted: Wanted) -> Result<(), Error> {
    let world = world();
    world.connect(Arc::new(Agent::new(move || {
        launch::command(arguments.clone())
    })));
    let own = world.clone();
    let work = async move {
        let run = own.function("gateway.run_exit_backstop:exit_after_teardown");
        let start = own.name("gateway.run_bootstrap:start_gateway")?;
        let mut args = wanted.args.clone();
        args.items.insert(0, start);
        let gateway = wanted.context(&own).scope(own.run(&run, args));
        let code = match gateway.await {
            Ok(is_good) => i32::from(!own.is_true(&is_good).await?),
            Err(error) if error.class() == "builtins:SystemExit" => match error.args().first() {
                None | Some(Val::None) => 0,
                Some(code) => code
                    .int()
                    .and_then(|code| i32::try_from(code).ok())
                    .unwrap_or(1),
            },
            Err(error) => {
                atexit::run(&own).await?;
                return Err(error);
            }
        };
        let end = own.function("gateway.run:_exit_after_graceful_shutdown");
        own.run(&end, Args::new([code.into()])).await
    };
    world.block_on(runtime, work).map(drop)
}

#[cfg(test)]
mod cases;
mod hermes;
#[cfg(test)]
mod plugin;
#[cfg(test)]
mod turn;

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use ferrmes_objects::Native;

    use super::*;

    #[test]
    fn a_name_is_in_the_lists_one_time() {
        let mut seen = HashSet::new();
        let twice: Vec<_> = names()
            .flatten()
            .filter(|(name, native)| !seen.insert((*name, matches!(native, Native::Code(_)))))
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(twice, [""; 0], "the last one of them wins without a word");
    }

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
