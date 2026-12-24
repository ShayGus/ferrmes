//! The work that is still open. The gateway counts it before it stops, and tells other programs what it is.
//!
//! An answer in a chat is only one kind of work. Timed jobs, requests to the HTTP server and helpers of the agent run
//! at other places, so each kind has its own count.

use serde_json::{Value, json};

use super::{HELPERS, MANAGED, PENDING};
use crate::gateway::{
    access::settings::{as_float, float},
    commands::step::{Step, except},
    life::objects::one_digit,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Tuple},
    },
};

const DROP_WORKER: &str = "gateway.run_shutdown:GatewayShutdownMixin._track_deferred_agent_worker.<locals>._discard_worker";
const API_SERVER: &str = "gateway.run_shutdown:Platform.API_SERVER";
const MODULES: &str = "gateway.run_shutdown:sys.modules";
const JOBS: &str = "cron.scheduler:get_running_job_details";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(HELPERS, |call| async {
        let helpers = Live::name(call, "agent.subagents.background:active_count");
        let count = except(helpers.call::<Value>("", ()).await)?;
        Ok::<_, HermesError>(count.unwrap_or(0.into()))
    }),
    method!("GatewayShutdownMixin._active_work_count", |runner| async {
        Ok::<_, HermesError>(
            count(runner, "_running_agent_count").await?
                + managed(runner).await?
                + count(runner, "_active_cron_job_count").await?
                + count(runner, "_active_api_run_count").await?
                + count(runner, "_active_deferred_agent_worker_count").await?
                + helpers(runner).await?,
        )
    }),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._running_cron_job_count",
        |call| async {
            let jobs = Live::name(call, "cron.scheduler:get_running_job_ids");
            let running = jobs.part_of("", ()).await?.length().await?;
            Ok::<_, HermesError>(
                i64::try_from(running).unwrap_or(i64::MAX) + starting(&jobs).await?,
            )
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._cron_fire_admissions",
        |call| async {
            let modules = Live::name(call, MODULES);
            let Some(fires) = modules.make("get", ["gateway.cron_fire"]).await? else {
                return Ok(0);
            };
            fires.call::<i64>("admissions_in_flight", ()).await
        }
    ),
    method!(
        "GatewayShutdownMixin._active_cron_job_count",
        |runner| async {
            let running = except(count(runner, "_running_cron_job_count").await)?;
            Ok::<_, HermesError>(running.unwrap_or_default())
        }
    ),
    method!("GatewayShutdownMixin._api_server_hook", |runner,
                                                      name: String,
                                                      args: Items<
        Value,
    >| async {
        let Some(adapters) = runner.child("adapters").await? else {
            return Ok(0);
        };
        // Only the HTTP server of the first profile listens, so only it has this work.
        let server = adapters.make("get", [runner.other(API_SERVER)]).await?;
        let Some(server) = server else {
            return Ok(0);
        };
        let Some(hook) = server.child(&name).await? else {
            return Ok(0);
        };
        if !runner.function("builtins:callable", [&hook]).await? {
            return Ok(0);
        }
        let found = hook.part_of("", args.0).await?;
        let found: i64 = runner.function("builtins:int", [found]).await?;
        Ok::<_, HermesError>(found.max(0))
    }),
    method!(
        "GatewayShutdownMixin._active_api_run_count",
        |runner| async {
            let work = runner.call::<i64>("_api_server_hook", ["active_agent_work_count"]);
            Ok::<_, HermesError>(except(work.await)?.unwrap_or_default())
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._active_api_worker_count",
        |call| async {
            // The adapter is gone when this is asked. Its threads can still work.
            let modules = Live::name(call, MODULES);
            let runs = modules
                .make("get", ["gateway.platforms.api_server_runs"])
                .await?;
            let Some(runs) = runs else {
                return Ok(0);
            };
            let count = async {
                let threads = runs.part_of("api_worker_live_count", ()).await?;
                runs.function::<i64>("builtins:int", [threads]).await
            };
            Ok::<_, HermesError>(except(count.await)?.unwrap_or_default().max(0))
        }
    ),
    method!(
        "GatewayShutdownMixin._interrupt_api_server_runs",
        |runner, reason: Value| async {
            let work = runner.call::<i64>("_api_server_hook", ("interrupt_active_runs", reason));
            Ok::<_, HermesError>(except(work.await)?.unwrap_or_else(|error| {
                let error = error.text();
                tracing::debug!("Failed interrupting api_server runs during shutdown: {error}");
                0
            }))
        }
    ),
    method!(
        "GatewayShutdownMixin._mark_api_runs_shutdown_requested",
        |runner| async {
            let work = runner.call::<i64>("_api_server_hook", ["mark_shutdown_requested"]);
            Ok::<_, HermesError>(except(work.await)?.unwrap_or_else(|error| {
                let error = error.text();
                tracing::debug!("Failed marking api_server runs as shutdown-requested: {error}");
                0
            }))
        }
    ),
    method!(
        "GatewayShutdownMixin._active_deferred_agent_worker_count",
        |runner| async {
            let mut open = 0;
            for (worker, _) in workers(runner).await? {
                open += i64::from(!worker.call::<bool>("done", ()).await?);
            }
            Ok::<_, HermesError>(open)
        }
    ),
    method!(
        "GatewayShutdownMixin._track_deferred_agent_worker",
        |runner| async {
            let (future, agent) = (runner.given("future"), runner.given("agent"));
            let workers = if let Some(workers) = runner.child("_deferred_agent_workers").await? {
                workers
            } else {
                let workers = runner.other("builtins:dict").part_of("", ()).await?;
                runner.set("_deferred_agent_workers", &workers).await?;
                workers
            };
            workers.put("", &future, agent).await?;
            let drop = json!({"workers": workers});
            let drop = runner.callback(DROP_WORKER, drop, &["done_future"]).await?;
            future.call::<Value>("add_done_callback", [drop]).await?;
            Ok::<_, HermesError>(())
        }
    ),
    inner!(DROP_WORKER, |call| async {
        let (workers, future) = (
            Live::argument(call, "workers"),
            Live::argument(call, "done_future"),
        );
        workers.call::<Value>("pop", (&future, ())).await?;
        // Nobody waits for this worker any more. Python complains about an error that nobody reads.
        if !future.call::<bool>("cancelled", ()).await? {
            drop(except(future.make("exception", ()).await)?);
        }
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewayShutdownMixin._interrupt_deferred_agent_workers",
        |runner, reason: Value| async {
            let mut interrupted = 0;
            let mut seen: Vec<Live<'_>> = Vec::new();
            for (worker, agent) in workers(runner).await? {
                let Some(agent) = agent else {
                    continue;
                };
                if worker.call("done", ()).await? || is_one_of(&agent, &seen).await? {
                    continue;
                }
                match except(super::interrupt(runner, &agent, &reason).await)? {
                    Ok(()) => interrupted += 1,
                    Err(error) => {
                        let error = error.text();
                        tracing::debug!(
                            "Failed interrupting deferred agent worker during shutdown: {error}"
                        );
                    }
                }
                seen.push(agent);
            }
            Ok::<_, HermesError>(interrupted)
        }
    ),
    method!("GatewayShutdownMixin._drain_work_counts", |runner| async {
        let mut jobs = count(runner, "_active_cron_job_count").await?;
        if let Ok(Some(open)) = except(jobs_to_wait_for(runner).await)? {
            jobs = open;
        }
        let answers = count(runner, "_running_agent_count").await? + managed(runner).await?;
        let items = (
            answers,
            jobs,
            count(runner, "_active_api_run_count").await?,
            count(runner, "_active_deferred_agent_worker_count").await?,
            helpers(runner).await?,
        );
        Ok::<_, HermesError>(Tuple { items })
    }),
    method!("GatewayShutdownMixin._wedged_agent_count", |runner| async {
        Ok::<_, HermesError>(
            count(runner, "_wedged_chat_agent_count").await?
                + count(runner, "_wedged_cron_job_count").await?,
        )
    }),
    method!(
        "GatewayShutdownMixin._restart_wait_cron_counts",
        |runner| async {
            let counts =
                runner.function::<Value>("cron.scheduler:get_restart_wait_cron_counts", ());
            if let Ok(counts) = except(counts.await)? {
                return Ok(counts);
            }
            let jobs = count(runner, "_active_cron_job_count").await?;
            Ok::<_, HermesError>(json!({"awaitable": jobs, "wedged": 0, "restart_safe": 0}))
        }
    ),
    method!(
        "GatewayShutdownMixin._wedged_cron_job_count",
        |runner| async { jobs(runner, "wedged").await }
    ),
    method!(
        "GatewayShutdownMixin._restart_safe_cron_count",
        |runner| async { jobs(runner, "restart_safe").await }
    ),
    method!(
        "GatewayShutdownMixin._wedged_chat_agent_count",
        |runner| async { silent_answers(runner).await }
    ),
    method!(
        "GatewayShutdownMixin._awaitable_work_count",
        |runner| async {
            let answers = count(runner, "_running_agent_count").await?
                + managed(runner).await?
                + count(runner, "_active_api_run_count").await?
                + count(runner, "_active_deferred_agent_worker_count").await?;
            let silent = count(runner, "_wedged_chat_agent_count").await?;
            let jobs = jobs(runner, "awaitable").await?;
            Ok::<_, HermesError>((answers - silent).max(0) + helpers(runner).await? + jobs)
        }
    ),
    method!(
        "GatewayShutdownMixin._describe_active_work",
        |runner| async { describe(runner).await }
    ),
    method!(
        "GatewayShutdownMixin._scale_to_zero_has_live_background_work",
        |runner| async { works_in_the_background(runner).await }
    ),
];

/// What a method of the gateway counts.
pub(super) async fn count(runner: &Live<'_>, method: &str) -> Step<i64> {
    runner.call(method, ()).await
}

/// The answers that a separate worker program makes.
pub(super) async fn managed(runner: &Live<'_>) -> Step<i64> {
    runner.function(MANAGED, [runner]).await
}

/// The helpers of the agent that work in the background.
pub(super) async fn helpers(runner: &Live<'_>) -> Step<i64> {
    runner.function(HELPERS, ()).await
}

/// The timed jobs that begin at this moment.
async fn starting(any: &Live<'_>) -> Step<i64> {
    let starting = "gateway.run_shutdown:GatewayShutdownMixin._cron_fire_admissions";
    any.function(starting, ()).await
}

async fn jobs(runner: &Live<'_>, kind: &str) -> Step<i64> {
    let counts = runner.part_of("_restart_wait_cron_counts", ()).await?;
    counts.call("__getitem__", [kind]).await
}

/// The workers that went on after their answer had ended, each with its agent.
async fn workers<'a>(runner: &Live<'a>) -> Step<Vec<(Live<'a>, Option<Live<'a>>)>> {
    let Some(workers) = runner.child("_deferred_agent_workers").await? else {
        return Ok(Vec::new());
    };
    if !workers.is_one_of(&["builtins:dict"]).await? {
        return Ok(Vec::new());
    }
    let pairs = workers.part_of("items", ()).await?;
    let pairs = runner.other("builtins:list").part_of("", [pairs]).await?;
    let mut found = Vec::new();
    for index in 0..pairs.length().await? {
        if let Some(pair) = pairs.item(index).await?
            && let Some(worker) = pair.item(0).await?
        {
            found.push((worker, pair.item(1).await?));
        }
    }
    Ok(found)
}

async fn is_one_of(one: &Live<'_>, all: &[Live<'_>]) -> Step<bool> {
    for other in all {
        if one.same(other).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Before a restart, only the timed jobs that cannot go on without this gateway count.
async fn jobs_to_wait_for(runner: &Live<'_>) -> Step<Option<i64>> {
    let running = runner.other(JOBS);
    let is_restart: Option<Value> = runner.known_field("_restart_requested").await?;
    if !is_restart.is_some_and(|is_restart| is_true(&is_restart)) {
        return Ok(None);
    }
    let running: Vec<Value> = running.call("", ()).await?;
    let mut open = starting(runner).await?;
    for job in &running {
        let is_safe = job.get("restart_safe");
        let is_safe =
            is_safe.ok_or_else(|| HermesError::new("builtins:KeyError", "restart_safe"))?;
        open += i64::from(!is_true(is_safe));
    }
    Ok(Some(open))
}

/// The time in seconds since an agent did something. `None` is an agent that does not tell it.
async fn silence(agent: &Live<'_>) -> Step<Option<f64>> {
    let Some(summary) = summary(agent).await? else {
        return Ok(None);
    };
    let Ok(Value::Object(summary)) = except(summary)? else {
        return Ok(None);
    };
    let age = summary.get("seconds_since_activity");
    Ok(age.map_or(Some(0.0), as_float))
}

/// What an agent does now. `None` is an agent without this method.
async fn summary(agent: &Live<'_>) -> Step<Option<Step<Value>>> {
    const SUMMARY: &str = "get_activity_summary";
    let Some(summary) = agent.child(SUMMARY).await? else {
        return Ok(None);
    };
    if !agent.function("builtins:callable", [&summary]).await? {
        return Ok(None);
    }
    Ok(Some(summary.call("", ()).await))
}

/// The agents that did nothing for longer than an answer may take. A restart does not wait for them, because it is the
/// only thing that helps them.
async fn silent_answers(runner: &Live<'_>) -> Step<i64> {
    let limit: Value = runner
        .function("gateway.run:_float_env", ("HERMES_AGENT_TIMEOUT", 1800))
        .await?;
    let limit = as_float(&limit).unwrap_or_default();
    if limit <= 0.0 {
        return Ok(0);
    }
    let workers = "gateway.run_shutdown:wedged_managed_turn_count";
    let mut silent: i64 = runner.function(workers, (runner, float(limit))).await?;
    let Some(running) = runner.child("_running_agents").await? else {
        return Ok(silent);
    };
    let pending = runner.other(PENDING);
    let agents = running.part_of("values", ()).await?;
    let agents = runner.other("builtins:list").part_of("", [agents]).await?;
    for index in 0..agents.length().await? {
        if let Some(agent) = agents.item(index).await?
            && !agent.same(&pending).await?
            && let Some(age) = silence(&agent).await?
        {
            silent += i64::from(age >= limit);
        }
    }
    Ok(silent)
}

/// Each piece of open work, for `hermes update` and `hermes gateway status`. Something that cannot be read is not in it.
async fn describe(runner: &Live<'_>) -> Step<Vec<Value>> {
    let now: f64 = runner
        .function("gateway.run_shutdown:time.time", ())
        .await?;
    let pid: Value = runner
        .function("gateway.run_shutdown:os.getpid", ())
        .await?;
    let mut units = answers(runner, now, &pid).await?;
    if let Ok(jobs) = except(jobs_of(runner, &pid).await)? {
        units.extend(jobs);
    }
    units.extend(list(runner, "gateway.run_shutdown:uncounted_runtime_work_units").await?);
    for (kind, method) in [
        ("api", "_active_api_run_count"),
        ("deferred", "_active_deferred_agent_worker_count"),
    ] {
        let unit = json!({"kind": kind, "pid": pid});
        let count = count(runner, method).await?;
        units.extend((0..count).map(|_| unit.clone()));
    }
    let background = list(runner, "gateway.restart_when_idle:background_units");
    if let Ok(background) = except(background.await)? {
        units.extend(background);
    }
    Ok(units)
}

async fn list(runner: &Live<'_>, name: &str) -> Step<Vec<Value>> {
    let Items(units) = runner.function(name, [runner]).await?;
    Ok(units)
}

/// The open answers in the chats.
async fn answers(runner: &Live<'_>, now: f64, pid: &Value) -> Step<Vec<Value>> {
    let sessions = runner.part_of("_sessions_map", ()).await?;
    let sessions = sessions.part_of("items", ()).await?;
    let sessions = runner
        .other("builtins:list")
        .part_of("", [sessions])
        .await?;
    let pending = runner.other(PENDING);
    let mut units = Vec::new();
    for index in 0..sessions.length().await? {
        let Some(pair) = sessions.item(index).await? else {
            continue;
        };
        let turn = pair.part_of("__getitem__", [1]).await?.part("turn").await?;
        let Some(agent) = turn.child("agent").await? else {
            continue;
        };
        let key: Value = pair.value(0).await?;
        let mut unit = json!({"kind": "chat", "session": key, "pid": pid});
        let start: Value = turn.field("started_ts").await?;
        if let Some(start) = as_float(&start).filter(|start| *start != 0.0) {
            unit["elapsed_s"] = one_digit(now - start).into();
        }
        if !agent.same(&pending).await? {
            unit["model"] = agent.known_field("model").await?.unwrap_or_default();
            if let Some(summary) = summary(&agent).await?
                && let Ok(Value::Object(summary)) = except(summary)?
            {
                let known = |name| summary.get(name).cloned().unwrap_or_default();
                unit["current_tool"] = known("current_tool");
                unit["idle_s"] = known("seconds_since_activity");
            }
        }
        units.push(unit);
    }
    Ok(units)
}

/// The timed jobs that run now. The separate program of a job has its own number.
async fn jobs_of(runner: &Live<'_>, pid: &Value) -> Step<Vec<Value>> {
    let stuck: Live<'_> = runner
        .other("cron.scheduler:get_wedged_job_ids")
        .part_of("", ())
        .await?;
    let running: Vec<Value> = runner.function(JOBS, ()).await?;
    let mut units = Vec::new();
    for job in running {
        let worker = &job["worker_pid"];
        let is_external = is_true(worker);
        units.push(json!({
            "kind": "cron",
            "job_id": job["job_id"],
            "elapsed_s": job["elapsed_s"],
            "pid": if is_external { worker } else { pid },
            "external": is_external,
            "wedged": stuck.call::<bool>("__contains__", [&job["job_id"]]).await?,
            "restart_safe": is_true(&job["restart_safe"]),
        }));
    }
    Ok(units)
}

/// Whether something in the background would be lost when the machine sleeps. The tasks that always run do not count.
async fn works_in_the_background(runner: &Live<'_>) -> Step<bool> {
    let tasks = runner.part("_background_tasks").await?;
    let tasks = runner.other("builtins:list").part_of("", [tasks]).await?;
    for index in 0..tasks.length().await? {
        let Some(task) = tasks.item(index).await? else {
            continue;
        };
        let is_open = !task.call::<bool>("done", ()).await?;
        let always: Option<Value> = task.known_field("_hermes_supervised_watcher").await?;
        if is_open && !always.is_some_and(|always| is_true(&always)) {
            return Ok(true);
        }
    }
    let helpers = async {
        let count: i64 = runner
            .function("agent.subagents.background:active_count", ())
            .await?;
        Ok(count > 0)
    };
    if probe(runner, "async-delegation", helpers).await? {
        return Ok(true);
    }
    let programs = async {
        let programs = runner.other("terminal_backends.process_registry:process_registry");
        let is_any: Value = programs.call("has_any_active", ()).await?;
        Ok(is_true(&is_any) || programs.part("pending_watchers").await?.is_true().await?)
    };
    probe(runner, "bg-work", programs).await
}

/// The answer to one question. A question that cannot be answered counts as no.
async fn probe(
    runner: &Live<'_>,
    label: &str,
    work: impl Future<Output = Step<bool>>,
) -> Step<bool> {
    match except(work.await)? {
        Ok(found) => Ok(found),
        Err(error) => {
            let text = format!("scale-to-zero {label} check failed");
            super::log(runner, "debug", &text, &error).await?;
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_has_one_digit_after_the_point() {
        assert_eq!(one_digit(12.345), json!(12.3));
        assert_eq!(one_digit(0.0), json!(0.0));
    }
}
