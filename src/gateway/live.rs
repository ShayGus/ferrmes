//! The gateway without the Python gateway: the functions of Rust work on the objects of the store.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    process::ExitStatus,
    sync::{Arc, LazyLock, OnceLock},
};

use ferrmes_agent::{Agent, Outcome, Wanted, launch};
use ferrmes_objects::{Args, CONTEXT_NAMES, Error, Names, Native, Val, World, is_method_of_data};
use ferrmes_stdlib::{atexit, environ};
use tokio::runtime::Runtime;

use super::{GatewayProblem, pieces};

/// The store with the functions of Rust.
pub(super) fn world() -> World {
    let parts = parts().into_iter().flat_map(|(part, lists)| {
        let is_here = move |(name, native): &&(&str, Native)| {
            is_here(part)
                || is_module_here(name)
                || matches!(native, Native::Code(_)) && is_never_left_out(name)
        };
        lists.into_iter().flatten().filter(is_here)
    });
    let names = names().flatten().chain(parts);
    World::without(is_left_out, names, pieces::with_helpers(), environ::get)
}

fn names() -> impl Iterator<Item = Names> {
    [
        CONTEXT_NAMES,
        callback::NAMES,
        hermes::NAMES,
        ferrmes_contracts::NAMES,
        ferrmes_slack::objects::NAMES,
        ferrmes_telegram::live::NAMES,
    ]
    .into_iter()
    .chain(ferrmes_agent::NAMES.iter().copied())
    .chain(ferrmes_stdlib::NAMES.iter().copied())
    .chain(ferrmes_web_objects::names())
    .chain(ferrmes_email::names())
    .chain(ferrmes_boards::SETUP.iter().copied())
    .chain(ferrmes_discord::objects::NAMES.iter().copied())
    .chain(ferrmes_google_chat::NAMES.iter().copied())
    .chain(ferrmes_matrix::NAMES.iter().copied())
    .chain(ferrmes_teams::NAMES.iter().copied())
}

/// The parts of Hermes that the gateway shares with the agent.
fn parts() -> [(&'static str, Vec<Names>); 6] {
    let all = |lists: &[&[Names]]| lists.concat();
    [
        ("boards", all(&ferrmes_boards::NAMES)),
        ("jobs", all(ferrmes_background::NAMES)),
        ("shared", ferrmes_shared::names().collect()),
        // Code for the arguments that a rule does not know.
        ("spare", ferrmes_spare::NAMES.to_vec()),
        ("storage", ferrmes_storage::names().collect()),
        ("talk", ferrmes_talk::NAMES.to_vec()),
    ]
}

/// The variable with the parts that Rust does itself: some of their names with commas between them, or `all`.
const PARTS: &str = "FERRMES_PARTS";
/// The parts that Rust does when the variable is not set. The Python program does the others, until a comparison with
/// Hermes is the same for them.
const READY: &str = "";

fn chosen() -> &'static str {
    static CHOSEN: LazyLock<String> =
        LazyLock::new(|| environ::get(PARTS).unwrap_or_else(|| READY.to_owned()));
    &CHOSEN
}

fn is_here(part: &str) -> bool {
    chosen() == "all" || chosen().split(',').any(|chosen| chosen == part)
}

/// The modules beside the gateway that the store always has.
const WITH_THE_GATEWAY: [&str; 9] = [
    "agent.secret_scope",
    "hermes_cli.config_backend_selection",
    "hermes_cli.config_model_section",
    "hermes_cli.config_read_errors",
    "hermes_cli.profile_env",
    "logging",
    "logging.handlers",
    "queue",
    "shlex",
];

/// Whether the store runs this function, also when the Python program has its module. Python cannot find a function
/// that another function made (`<locals>`) by its name.
fn is_never_left_out(name: &str) -> bool {
    name.contains("<locals>") || is_method_of_data(name)
}

fn module_of(name: &str) -> &str {
    name.split(':').next().unwrap_or_default()
}

fn is_of_gateway(module: &str) -> bool {
    let first = module.split('.').next().unwrap_or_default();
    ["gateway", "tui_gateway", "plugins", "email"].contains(&first)
}

/// Modules that have no function in Rust, but an object that both programs use. Rust has the object.
const WITH_OBJECTS: [(&str, &str); 1] = [("cron.scheduler_liveness", "jobs")];

/// The parts of each module outside of the gateway that Rust has. A module can be in two parts.
static PARTS_OF: LazyLock<BTreeMap<&str, BTreeSet<&str>>> = LazyLock::new(|| {
    let with_objects = WITH_OBJECTS.map(|(module, part)| (module, BTreeSet::from([part])));
    let mut all = BTreeMap::from(with_objects);
    for (part, lists) in parts() {
        for (name, native) in lists.into_iter().flatten() {
            if matches!(native, Native::Code(_)) {
                all.entry(module_of(name)).or_default().insert(part);
            }
        }
    }
    // Some modules have only functions that were written by hand.
    let mut by_hand = BTreeMap::new();
    for (part, rule) in pieces::by_part() {
        by_hand.entry(module_of(rule.name)).or_insert(part);
    }
    for (module, part) in by_hand {
        all.entry(module).or_insert_with(|| BTreeSet::from([part]));
    }
    all.retain(|module, _| !is_of_gateway(module));
    all
});

/// Whether the store has the module of this name because of a chosen part.
fn is_module_here(name: &str) -> bool {
    let parts = PARTS_OF.get(module_of(name));
    parts.is_some_and(|parts| parts.iter().any(|part| is_here(part)))
}

/// Whether the Python program has this module or function of Hermes.
fn is_left_out(name: &str) -> bool {
    let module = module_of(name);
    chosen() != "all"
        && !is_of_gateway(module)
        && !is_never_left_out(name)
        && !WITH_THE_GATEWAY.contains(&module)
        && !is_module_here(name)
}

/// The modules outside of the gateway that have a function in Rust, but are in no part. The agent has them.
fn in_no_part() -> BTreeSet<&'static str> {
    let modules = pieces::with_helpers().map(|rule| module_of(rule.name));
    modules
        .filter(|module| !is_of_gateway(module) && !WITH_THE_GATEWAY.contains(module))
        .filter(|module| !PARTS_OF.contains_key(module))
        .collect()
}

/// Writes for each module of the chosen parts what the Python program still does. `FERRMES_LOG=ferrmes=info` shows it.
fn say_what_is_left(world: &World) {
    let modules = in_no_part();
    tracing::info!(
        ?modules,
        "the Python program does these modules, which are in no part"
    );
    for (module, parts) in &*PARTS_OF {
        let parts: Vec<_> = parts.iter().filter(|part| is_here(part)).collect();
        if parts.is_empty() {
            continue;
        }
        let start = format!("{module}:");
        if is_left_out(&start) {
            tracing::error!(
                ?parts,
                module,
                "the Python program does this module of a chosen part"
            );
            continue;
        }
        let functions = world.missing(&start);
        if functions.is_empty() {
            tracing::info!(?parts, module, "Rust does this module");
        } else {
            tracing::info!(
                ?parts,
                module,
                ?functions,
                "Rust does this module, but the Python program does these functions"
            );
        }
    }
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
    say_what_is_left(&world);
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
mod alone;
mod callback;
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

    use super::*;

    #[test]
    fn a_name_is_in_the_lists_one_time() {
        let mut seen = HashSet::new();
        let parts = parts().into_iter().flat_map(|(_, names)| names);
        let twice: Vec<_> = names()
            .chain(parts)
            .flatten()
            .filter(|(name, native)| !seen.insert((*name, matches!(native, Native::Code(_)))))
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(twice, [""; 0], "the last one of them wins without a word");
    }

    /// The Python program does such a module, also when all functions of it are in Rust.
    #[test]
    fn only_modules_of_the_agent_are_in_no_part() {
        assert_eq!(in_no_part(), BTreeSet::new());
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
