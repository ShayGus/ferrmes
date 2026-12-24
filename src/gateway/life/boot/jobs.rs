//! The clock for the timed jobs, and the thread that cleans up. Both work beside the event loop until the gateway ends.

use serde_json::{Value, json};

use super::{
    TO_THREAD,
    objects::{is_on, things},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, known_repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Tuple,
    },
};

const TICKER: &str = "gateway.run_bootstrap:_start_cron_ticker";
const HOMES: &str = "gateway.run_bootstrap:_start_cron_ticker.<locals>.homes";
const CAN_RUN: &str = "gateway.run_bootstrap:_start_cron_ticker.<locals>.can_dispatch";
const BUILT_IN: &str = "cron.scheduler_provider:InProcessCronScheduler";
const PROFILE_HOMES: &str = "gateway.run:_cron_tick_profile_homes";
const START_WRITER: &str = "gateway.runtime_ownership:process_ownership.start_writer";
const DISARM: &str = "cron.scheduler_provider:disarm_external_schedules";
const LOOP: &str = "gateway.run:asyncio.get_running_loop";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_bootstrap:_start_gateway_start_cron_and_housekeeping",
        |call| async { start_all(&Live::argument(call, "runner")).await }
    ),
    flow!(TICKER, |call| async {
        start_ticker(&Live::argument(call, "runner")).await
    }),
    inner!(HOMES, |call| async {
        let runner = Live::argument(call, "runner");
        // A new profile gets its jobs without a restart.
        let settings = runner.child("config").await?;
        runner.function::<Value>(PROFILE_HOMES, [settings]).await
    }),
    inner!(CAN_RUN, |call| async {
        let runner = Live::argument(call, "runner");
        let ends = is_true(&runner.field("_draining").await?)
            || is_true(&runner.field("_external_drain_active").await?);
        Ok::<_, HermesError>(!ends)
    }),
    flow!(
        "gateway.run_bootstrap:fall_back_to_builtin_cron",
        |call| async { fall_back(&Live::argument(call, "runner")).await }
    ),
];

async fn event<'a>(any: &Live<'a>) -> Step<Live<'a>> {
    any.other("gateway.run_bootstrap:threading.Event")
        .part_of("", ())
        .await
}

fn warn(name: &Value) {
    let name = str_of(name);
    tracing::warn!(
        "cron.provider '{name}' does not support multiplex_profiles; using built-in ticker"
    );
}

/// Starts the clock and the thread that cleans up, each with what stops it.
async fn start_all<'a>(
    runner: &Live<'a>,
) -> Step<Tuple<(Live<'a>, Live<'a>, Option<Live<'a>>, Live<'a>)>> {
    let stop = event(runner).await?;
    // The clock can stop alone, for example when the gateway gets an owner.
    let ticker_stop = event(runner).await?;
    runner.set("_cron_ticker_stop", &ticker_stop).await?;
    let settings = runner.child("config").await?;
    // The jobs of all profiles belong to this clock, also when only one profile has chat apps.
    let homes = match except(runner.made_by(PROFILE_HOMES, [settings]).await)? {
        Ok(homes) => homes,
        Err(error) => {
            let error = error.text();
            tracing::warn!("Could not resolve profile homes for cron: {error}");
            Some(runner.other("builtins:list").part_of("", ()).await?)
        }
    };
    let resolve = runner.other("cron.scheduler_provider:resolve_cron_scheduler");
    let wanted = resolve.part_of("", ()).await?;
    let provider = runner
        .other("cron.scheduler_provider:effective_cron_scheduler")
        .part_of_named("", [&wanted], json!({"ticked": homes}))
        .await?;
    runner.set("_cron_provider", &provider).await?;
    let is_quiet = "gateway.run_sessions_only:runner_sessions_only";
    let ticker = if is_true(&runner.function(is_quiet, [runner]).await?) {
        None
    } else {
        runner
            .made_by(TICKER, (runner, &provider, ticker_stop, &homes))
            .await?
    };
    runner.set("_cron_thread", &ticker).await?;
    if ticker.is_some() && !provider.same(&wanted).await? {
        warn(&wanted.field("name").await?);
        // Another service has a clock for these jobs still, and they would run two times.
        let how = json!({
            "target": runner.other(DISARM), "args": Tuple { items: (&wanted, &homes) }, "daemon": true,
            "name": "cron-disarm-external",
        });
        let thread = runner.other("gateway.run:threading.Thread");
        let thread = thread.part_of_named("", (), how).await?;
        thread.call::<Value>("start", ()).await?;
    }
    let how = json!({
        "adapters": runner.child("adapters").await?,
        "loop": runner.other(LOOP).part_of("", ()).await?,
        "cron_provider": ticker.as_ref().map(|_| &provider),
        "runner": runner, "cron_thread": ticker,
    });
    let how = json!({
        "target": runner.other("gateway.run:_start_gateway_housekeeping"), "args": Tuple { items: (&stop,) },
        "kwargs": how, "daemon": true, "name": "gateway-housekeeping",
    });
    let cleaner = runner
        .other("gateway.run:threading.Thread")
        .part_of_named("", (), how)
        .await?;
    runner.function::<Value>(START_WRITER, [&cleaner]).await?;
    Ok(Tuple {
        items: (stop, provider, ticker, cleaner),
    })
}

/// Starts the thread of the clock. The thread that cleans up starts it again when it breaks.
async fn start_ticker<'a>(runner: &Live<'a>) -> Step<Live<'a>> {
    let provider = runner.given("cron_provider");
    let stop = runner.given("cron_stop");
    let homes = runner.given("cron_profile_homes");
    let mut how = json!({
        "adapters": runner.child("adapters").await?,
        "loop": runner.other(LOOP).part_of("", ()).await?,
    });
    if provider.is_one_of(&[BUILT_IN]).await? {
        let known = json!({"runner": runner});
        if homes.is_true().await? {
            let look = runner.callback(HOMES, known.clone(), &[]).await?;
            how["profile_homes"] = json!(look);
            // A profile with a gateway of its own has a clock of its own.
            how["profile_gate"] = json!(runner.other("gateway.run:_cron_profile_gate"));
            // The answer of a job comes from the bot of its profile.
            how["profile_adapters"] = json!(runner.child("_profile_adapters").await?);
            how["profile_bot_platforms"] = json!(runner.child("_profile_bot_platforms").await?);
            how["default_profile"] = runner.field("_primary_profile_name").await?;
            let mut names = Vec::new();
            for profile in things(&homes).await? {
                let is_pair = profile.is_one_of(&["builtins:tuple"]).await?;
                let name: Value = if is_pair {
                    profile.value(0).await?
                } else {
                    profile.field("").await?
                };
                names.push(name);
            }
            let count = names.len();
            let names = known_repr(&names.into()).unwrap_or_default();
            tracing::info!("Cron scheduler will tick {count} profile(s): {names}");
        }
        how["can_dispatch"] = json!(runner.callback(CAN_RUN, known, &[]).await?);
    }
    let how = json!({"args": Tuple { items: (&stop,) }, "kwargs": how, "stop_event": stop});
    let start = provider.part("start").await?;
    let ticker = runner
        .other("cron.scheduler_thread:SupervisedTickerThread")
        .part_of_named("", [start], how)
        .await?;
    runner.function::<Value>(START_WRITER, [&ticker]).await?;
    Ok(ticker)
}

/// Starts the own clock when the host gets a second profile. A clock on another computer knows only one profile.
async fn fall_back(runner: &Live<'_>) -> Step<()> {
    let Some(current) = runner.child("_cron_provider").await? else {
        return Ok(());
    };
    if current.is_one_of(&[BUILT_IN]).await? || runner.child("_cron_thread").await?.is_none() {
        return Ok(());
    }
    let settings = runner.child("config").await?;
    let to_thread = runner.other(TO_THREAD);
    let look = runner.other(PROFILE_HOMES);
    let homes = to_thread.part_of("", (look, settings)).await?;
    let choose = runner.other("cron.scheduler_provider:effective_cron_scheduler");
    let provider = to_thread
        .part_of_named("", (choose, &current), json!({"ticked": homes}))
        .await?;
    // Another look can have changed it in the meantime.
    let now = runner.part("_cron_provider").await?;
    if provider.same(&current).await? || !now.same(&current).await? {
        return Ok(());
    }
    if !is_on(runner, "_running").await? || is_on(runner, "_draining").await? {
        return Ok(());
    }
    let stop = event(runner).await?;
    let ticker = runner
        .made_by(TICKER, (runner, &provider, &stop, &homes))
        .await?;
    // The old clock can work here too, when the other computer refused the login.
    runner.call::<Value>("_cron_ticker_stop.set", ()).await?;
    // One step, because another look must see both or none.
    let fields = json!({
        "_cron_ticker_stop": stop, "_cron_provider": provider, "_cron_thread": ticker,
    });
    runner.call::<Value>("__dict__.update", [fields]).await?;
    warn(&current.field("name").await?);
    let how = json!({"name": "cron-disarm-external", "args": Tuple { items: (&current, homes) }});
    let thread = runner
        .other("agent.memory_provider:spawn_context_thread")
        .part_of_named("", [runner.other(DISARM)], how)
        .await?;
    thread.call::<Value>("start", ()).await?;
    Ok(())
}
