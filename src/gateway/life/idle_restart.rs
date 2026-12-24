//! A restart that waits until the gateway has no work. It is `gateway/restart_when_idle.py` of Hermes.
//!
//! While it waits, the gateway answers each message as before. Work in the background counts too, because its result
//! starts a new answer later. Only a forced restart stops an open answer.

use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{first_letters, is_true, number, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Set, Tuple},
    },
};

const PID: &str = "gateway.restart_when_idle:os.getpid()";
const STATES: &str = "agent.subagents.background:_LIVE_STATES";
const HELPERS: &str = "agent.subagents.background:list_async_delegations()";
const PROGRAMS: &str = "terminal_backends.process_registry:process_registry";
const UNITS: &str = "gateway.restart_when_idle:background_units";
const ADAPTERS: &str = "gateway.restart_when_idle:_restart_ingress_adapters";
const RECOVERS: &str = "gateway.restart_when_idle:_ingress_recovering";
const IN_SCOPE: &str = "gateway.restart_when_idle:_run_in_adapter_scope";
const FUTURE: &str = "gateway.restart_when_idle:asyncio.ensure_future";
const WAIT_FOR: &str = "gateway.restart_when_idle:asyncio.wait_for";
const EVENT: &str = "gateway.restart_when_idle:asyncio.Event";
const RUN: &str = "gateway.restart_when_idle:request_restart.<locals>._run_restart";
/// The method of an adapter that stops new messages for a restart. Only Telegram has it.
const SETTLE: &str = "settle_inbound_for_restart";

/// The seconds between two looks at the open work.
const PAUSE: f64 = 0.1;
/// The seconds between two notes in the status file.
const STATUS_PAUSE: f64 = 30.0;
/// The seconds before the next try when Telegram did not stop its messages. Each next pause is twice as long.
const FIRST_RETRY: f64 = 5.0;
const LONGEST_RETRY: f64 = 60.0;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.restart_when_idle:delegation_units",
        &[PID, STATES, HELPERS],
        |call, now: f64| {
            let Set { items: states, .. }: Set<Value> = call.need(STATES)?;
            let (pid, helpers): (Value, Vec<Value>) = (call.need(PID)?, call.need(HELPERS)?);
            let live = helpers
                .iter()
                .filter(|helper| states.contains(&helper["status"]));
            live.map(|helper| helper_unit(helper, &pid, now))
                .collect::<Option<Vec<_>>>()?
        }
    ),
    flow!(
        "gateway.restart_when_idle:process_units",
        |call, now: f64| async { program_units(&Live::argument(call, "runner"), now).await }
    ),
    flow!(
        "gateway.restart_when_idle:queued_notice_units",
        |call| async { notice_units(&Live::argument(call, "runner")).await }
    ),
    flow!("gateway.restart_when_idle:background_units", |call| async {
        let runner = Live::argument(call, "runner");
        let now: f64 = runner
            .function("gateway.restart_when_idle:time.time", ())
            .await?;
        let mut units: Vec<Value> = runner
            .function("gateway.restart_when_idle:delegation_units", [now])
            .await?;
        units.extend(program_units(&runner, now).await?);
        units.extend(notice_units(&runner).await?);
        Ok::<_, HermesError>(units)
    }),
    plain!("gateway.restart_when_idle:_log_view", &[], |call,
                                                        units: Vec<
        Value,
    >| for_log(
        &units
    )),
    flow!("gateway.restart_when_idle:_idle", |call| async {
        is_idle(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.restart_when_idle:_restart_ingress_adapters",
        |call| async { adapters(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.restart_when_idle:_ingress_recovering",
        |call| async { recovers(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.restart_when_idle:_run_in_adapter_scope",
        |call, profile: Option<String>| async {
            let (runner, method) = (
                Live::argument(call, "runner"),
                Live::argument(call, "method"),
            );
            let Some(profile) = profile else {
                return method.make("", ()).await;
            };
            let scope = runner.other("gateway.run:_profile_runtime_scope");
            let home: Value = runner.call("_routed_profile_home", [profile]).await?;
            runner
                .within("_scope_or_null", (scope, home), method.make("", ()))
                .await
        }
    ),
    flow!(
        "gateway.restart_when_idle:_admitted_turn_keys",
        |call| async {
            Ok::<_, HermesError>(Set {
                items: open_chats(&Live::argument(call, "runner")).await?,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.restart_when_idle:_adapter_dispatch_busy",
        |call, admitted: Set<Value>| async {
            are_busy(&Live::argument(call, "adapters"), &admitted.items).await
        }
    ),
    flow!(
        "gateway.restart_when_idle:_settle_unless_forced",
        |call| async {
            let runner = Live::argument(call, "runner");
            settle(&runner, &runner.given("profile"), &runner.given("adapter")).await
        }
    ),
    flow!(
        "gateway.restart_when_idle:_try_idle_cutover",
        |call| async { cut_over(&Live::argument(call, "runner")).await }
    ),
    flow!("gateway.restart_when_idle:_resume_settled", |call| async {
        let (runner, settled) = (
            Live::argument(call, "runner"),
            Live::argument(call, "settled"),
        );
        let mut pairs = Vec::new();
        for index in 0..settled.length().await? {
            pairs.extend(settled.item(index).await?);
        }
        resume(&runner, &pairs).await
    }),
    flow!("gateway.restart_when_idle:await_idle", |call| async {
        wait(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.restart_when_idle:request_restart",
        |call, detached: Value, via_service: Value| async {
            request(&Live::argument(call, "runner"), &detached, &via_service).await
        }
    ),
    flow!(RUN, |call| async {
        run(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.restart_when_idle:force_stop_budgets",
        |call| async { stop_at_once(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.restart_when_idle:request_service_restart",
        |call| async {
            let runner = Live::argument(call, "runner");
            if request(&runner, &false.into(), &true.into()).await? {
                runner
                    .call::<Value>("__dict__.pop", ("_adopted_restart_plan", ()))
                    .await?;
                return Ok(true);
            }
            if is_stopping(&runner).await? || is_on(&runner, "_draining").await? {
                return Ok(false);
            }
            // Another restart waits already. The update takes it over, and a cancel gives its plan back.
            let items = (
                is_on(&runner, "_restart_detached").await?,
                is_on(&runner, "_restart_via_service").await?,
            );
            runner
                .call::<Value>(
                    "__dict__.setdefault",
                    ("_adopted_restart_plan", Tuple { items }),
                )
                .await?;
            set_plan(&runner, false, true).await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.restart_when_idle:force_restart",
        |call, detached: Value, via_service: Value| async {
            let runner = Live::argument(call, "runner");
            if is_stopping(&runner).await? {
                return Ok(false);
            }
            force_of(&runner).await?.call::<Value>("set", ()).await?;
            stop_at_once(&runner).await?;
            if !request(&runner, &detached, &via_service).await? {
                set_plan(&runner, detached, via_service).await?;
            }
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.restart_when_idle:cancel_update_pause",
        |call| async {
            let (is_cancelled, is_restored) = cancel(&Live::argument(call, "runner")).await?;
            Ok::<_, HermesError>(json!({"cancelled": is_cancelled, "plan_restored": is_restored}))
        }
    ),
];

/// `value or None` for a field of a dictionary.
fn known<'a>(of: &'a Value, name: &str) -> Option<&'a Value> {
    of.get(name).filter(|value| is_true(value))
}

/// The seconds since a time, with one digit after the point.
fn since(start: &Value, now: f64) -> Option<Value> {
    let age: f64 = format!("{:.1}", now - number(start)?).parse().ok()?;
    Some(age.into())
}

fn short(text: Option<&Value>) -> String {
    text.map_or_else(String::new, |text| {
        first_letters(&str_of(text), 80).to_owned()
    })
}

/// One helper of the agent that still works. `None` is a time that only Python can read.
fn helper_unit(helper: &Value, pid: &Value, now: f64) -> Option<Value> {
    let mut unit = json!({
        "kind": "delegation",
        "delegation_id": helper.get("delegation_id"),
        "goal": short(known(helper, "goal")),
        "pid": pid,
        "session": known(helper, "parent_session_id").or_else(|| known(helper, "session_key")),
    });
    let names = [
        ("parent_session_id", "parent_session_id"),
        ("session_key", "route"),
        ("profile_home", "profile_home"),
    ];
    for (name, new) in names {
        if let Some(value) = known(helper, name) {
            unit[new] = value.clone();
        }
    }
    if let Some(start) = known(helper, "dispatched_at") {
        unit["elapsed_s"] = since(start, now)?;
    }
    Some(unit)
}

/// The programs in the background that start a new answer when they end.
async fn program_units(runner: &Live<'_>, now: f64) -> Step<Vec<Value>> {
    let Some(watched) = runner.child("_live_process_watchers").await? else {
        return Ok(Vec::new());
    };
    let ids: Vec<Value> = runner.function("builtins:sorted", [watched]).await?;
    let mut units = Vec::new();
    for id in ids {
        let mut unit = json!({"kind": "process", "process_id": id});
        if let Some(program) = runner.other(PROGRAMS).make("get", [&id]).await? {
            let field = async |name: &str| program.field::<Value>(name).await;
            let (command, session) = (field("command").await?, field("session_key").await?);
            unit["pid"] = field("pid").await?;
            unit["command"] = short(Some(&command).filter(|command| is_true(command))).into();
            unit["session"] = if is_true(&session) {
                session
            } else {
                Value::Null
            };
            unit["exited"] = is_true(&field("exited").await?).into();
            let start = field("started_at").await?;
            if let Some(age) = Some(&start)
                .filter(|start| is_true(start))
                .and_then(|start| since(start, now))
            {
                unit["elapsed_s"] = age;
            }
        }
        units.push(unit);
    }
    Ok(units)
}

/// The results of helpers that wait for their answer. One that has no way to its chat does not hold the restart,
/// because the next gateway tries it again.
async fn notice_units(runner: &Live<'_>) -> Step<Vec<Value>> {
    let queue = runner.other(PROGRAMS).part("completion_queue").await?;
    let waiting = queue.part("queue").await?;
    let mut events: Vec<Value> = queue
        .hold("mutex", queue.function("builtins:list", [waiting]))
        .await?;
    if let Some(open) = runner.child("_async_notices_in_delivery").await? {
        events.extend(
            runner
                .function::<Vec<Value>>("builtins:list", [open])
                .await?,
        );
    }
    // The end of a program is not here, because the watcher of that program counts already.
    let is_result = |event: &&Value| {
        event
            .get("type")
            .is_some_and(|kind| kind == "async_delegation")
            && known(event, "_no_transport").is_none()
    };
    let unit = |event: &Value| {
        let mut unit = json!({
            "kind": "notice",
            "type": "async_delegation",
            "id": known(event, "delegation_id").or_else(|| event.get("session_id")),
            "session": known(event, "parent_session_id").or_else(|| known(event, "session_key")),
        });
        for (name, new) in [
            ("parent_session_id", "parent_session_id"),
            ("session_key", "route"),
        ] {
            if let Some(value) = known(event, name) {
                unit[new] = value.clone();
            }
        }
        unit
    };
    Ok(events.iter().filter(is_result).map(unit).collect())
}

/// The work for the log. The goals and the commands belong to the user, so they are not in it.
fn for_log(units: &[Value]) -> String {
    const NAMES: [&str; 6] = [
        "session",
        "delegation_id",
        "process_id",
        "id",
        "job_id",
        "pid",
    ];
    let units = units.iter().filter(|unit| unit.is_object()).map(|unit| {
        let kind = unit.get("kind").map_or_else(|| "None".to_owned(), str_of);
        let parts = NAMES
            .iter()
            .filter_map(|name| Some(format!("{name}={}", str_of(known(unit, name)?))));
        format!("{kind}({})", parts.collect::<Vec<_>>().join(", "))
    });
    let text = units.collect::<Vec<_>>().join("; ");
    if text.is_empty() {
        "nothing".to_owned()
    } else {
        text
    }
}

async fn open_work(runner: &Live<'_>) -> Step<String> {
    let units: Vec<Value> = runner.call("_describe_active_work", ()).await?;
    Ok(for_log(&units))
}

/// Whether nothing is open that the restart must wait for.
async fn is_idle(runner: &Live<'_>) -> Step<bool> {
    let count: i64 = runner.call("_awaitable_work_count", ()).await?;
    Ok(count <= 0 && !is_true(&runner.function(UNITS, [runner]).await?))
}

async fn is_on(runner: &Live<'_>, name: &str) -> Step<bool> {
    let value: Option<Value> = runner.known_field(name).await?;
    Ok(value.is_some_and(|value| is_true(&value)))
}

/// Whether the stop has begun. Then nobody can change the restart any more.
async fn is_stopping(runner: &Live<'_>) -> Step<bool> {
    Ok(runner.child("_stop_task").await?.is_some())
}

async fn can_settle(adapter: &Live<'_>) -> Step<bool> {
    let class = adapter
        .other("builtins:type")
        .part_of("", [adapter])
        .await?;
    Ok(adapter
        .other("builtins:getattr")
        .make("", (class, SETTLE, ()))
        .await?
        .is_some())
}

type Adapters<'a> = Vec<Tuple<(Value, Live<'a>)>>;

/// The adapters that must stop new messages before the restart, each with its profile.
async fn adapters<'a>(runner: &Live<'a>) -> Step<Adapters<'a>> {
    let mut found = Vec::new();
    let mut groups = vec![(Value::Null, runner.child("adapters").await?)];
    if let Some(profiles) = runner.child("_profile_adapters").await? {
        let names: Vec<Value> = runner.function("builtins:list", [&profiles]).await?;
        for name in names {
            let group = profiles.make("get", [&name]).await?;
            groups.push((name, group));
        }
    }
    for (profile, group) in groups {
        let Some(group) = group else {
            continue;
        };
        let group = runner
            .other("builtins:list")
            .part_of("", [group.part_of("values", ()).await?])
            .await?;
        for index in 0..group.length().await? {
            if let Some(adapter) = group.item(index).await?
                && can_settle(&adapter).await?
            {
                found.push(Tuple {
                    items: (profile.clone(), adapter),
                });
            }
        }
    }
    Ok(found)
}

/// Whether an adapter connects now. It can get messages before the gateway knows it.
async fn recovers(runner: &Live<'_>) -> Step<bool> {
    if let Some(connecting) = runner.child("_adapters_connecting").await? {
        let connecting = runner
            .other("builtins:list")
            .part_of("", [connecting])
            .await?;
        for index in 0..connecting.length().await? {
            if let Some(adapter) = connecting.item(index).await?
                && can_settle(&adapter).await?
            {
                return Ok(true);
            }
        }
    }
    let is_busy: Value = runner
        .function("gateway.run_idle_exit:_profile_start_busy", [runner])
        .await?;
    Ok(is_true(&is_busy))
}

/// The chats with an answer that the gateway counts already.
async fn open_chats(runner: &Live<'_>) -> Step<Vec<Value>> {
    let mut chats: Vec<Value> = match runner.child("_running_agents").await? {
        Some(running) => runner.function("builtins:list", [running]).await?,
        None => Vec::new(),
    };
    let list = runner.other("builtins:list");
    let authorities = runner
        .other("gateway.session_authorities:all_authorities")
        .part_of("", [runner])
        .await?;
    let authorities = list.part_of("", [authorities]).await?;
    for index in 0..authorities.length().await? {
        let Some(authority) = authorities.item(index).await? else {
            continue;
        };
        let open = runner.other("gateway.session_runtime_workers:executing_sessions");
        let open = list
            .part_of("", [open.part_of("", [authority]).await?])
            .await?;
        for index in 0..open.length().await? {
            if let Some(entry) = open.item(index).await?
                && let Some(live) = entry.item(1).await?
            {
                let route: Value = live.field("route").await?;
                if !chats.contains(&route) {
                    chats.push(route);
                }
            }
        }
    }
    Ok(chats)
}

/// Whether an adapter has a message that the gateway does not count yet, or an answer that it still sends.
async fn are_busy(adapters: &Live<'_>, open: &[Value]) -> Step<bool> {
    for index in 0..adapters.length().await? {
        let Some(pair) = adapters.item(index).await? else {
            continue;
        };
        let Some(adapter) = pair.item(1).await? else {
            continue;
        };
        for name in ["_active_sessions", "_pending_messages"] {
            let chats: Vec<Value> = adapter
                .function("builtins:list", [adapter.part(name).await?])
                .await?;
            if chats.iter().any(|chat| !open.contains(chat)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Stops the messages of one adapter. `false` means that a forced restart came first. Then the adapter goes back.
async fn settle(runner: &Live<'_>, profile: &Live<'_>, adapter: &Live<'_>) -> Step<bool> {
    let future = runner.other(FUTURE);
    let work = (runner, profile, adapter.part(SETTLE).await?);
    let work = future
        .later("", [runner.other(IN_SCOPE).later("", work).await?])
        .await?;
    let force = runner
        .part("_restart_force_event")
        .await?
        .later("wait", ())
        .await?;
    let force = future.later("", [force]).await?;
    let (Some(work), Some(force)) = (work, force) else {
        return Ok(false);
    };
    let first = json!({"return_when": "FIRST_COMPLETED"});
    let wait = runner.other("gateway.restart_when_idle:asyncio.wait");
    let waited = wait.make_named("", [[&work, &force]], first).await;
    force.call::<Value>("cancel", ()).await?;
    if !work.call::<bool>("done", ()).await? {
        work.call::<Value>("cancel", ()).await?;
        let gather = runner.other("gateway.restart_when_idle:asyncio.gather");
        gather
            .make_named("", [&work], json!({"return_exceptions": true}))
            .await?;
    }
    waited?;
    let is_cancelled: bool = work.call("cancelled", ()).await?;
    Ok(!is_cancelled && is_true(&work.call("result", ()).await?))
}

/// Stops new messages and looks again for open work. Only without any, the gateway closes its door. Returns the
/// adapters that it stopped, and nothing when the restart must wait.
async fn cut_over<'a>(runner: &Live<'a>) -> Step<Option<Vec<Live<'a>>>> {
    let find = runner.other(ADAPTERS);
    let adapters = find.part_of("", [runner]).await?;
    let recovers =
        async || Ok::<_, HermesError>(is_true(&runner.function(RECOVERS, [runner]).await?));
    if recovers().await? || are_busy(&adapters, &open_chats(runner).await?).await? {
        return Ok(None);
    }
    let mut settled = Vec::new();
    let work = async {
        for index in 0..adapters.length().await? {
            let Some(pair) = adapters.item(index).await? else {
                continue;
            };
            let settle = "gateway.restart_when_idle:_settle_unless_forced";
            let parts = (runner, pair.value::<Value>(0).await?, pair.item(1).await?);
            if !runner.function::<bool>(settle, parts).await? {
                return Ok(false);
            }
            settled.push(pair);
        }
        // A new adapter can be there now, or a last message that started an answer.
        if is_stopping(runner).await?
            || runner.call("_restart_force_event.is_set", ()).await?
            || recovers().await?
        {
            return Ok(false);
        }
        let now = find.part_of("", [runner]).await?;
        if !runner
            .function::<bool>("operator:eq", (&adapters, now))
            .await?
            || !is_idle(runner).await?
        {
            return Ok(false);
        }
        let admitted = Set {
            items: open_chats(runner).await?,
            is_frozen: false,
        };
        let is_waiting = runner.other("gateway.restart_when_idle:any_buffered_input");
        let is_waiting: Value = is_waiting
            .call_named("", [runner], json!({"admitted": admitted}))
            .await?;
        if is_true(&is_waiting) {
            return Ok(false);
        }
        runner.set("_draining", true).await?;
        Ok::<_, HermesError>(true)
    };
    let is_done = work.await;
    if !matches!(is_done, Ok(true)) && !settled.is_empty() && !is_stopping(runner).await? {
        resume(runner, &settled).await?;
    }
    Ok(is_done?.then_some(settled))
}

/// Lets the adapters take messages again. The first error goes to the caller after all of them had their turn.
async fn resume(runner: &Live<'_>, settled: &[Live<'_>]) -> Step<()> {
    let mut work = Vec::new();
    for pair in settled {
        let profile: Value = pair.value(0).await?;
        if let Some(adapter) = pair.item(1).await? {
            let parts = (
                runner,
                profile,
                adapter.part("resume_inbound_after_restart").await?,
            );
            work.extend(runner.other(IN_SCOPE).later("", parts).await?);
        }
    }
    let gather = runner.other("gateway.restart_when_idle:asyncio.gather");
    let Some(results) = gather
        .make_named("", work, json!({"return_exceptions": true}))
        .await?
    else {
        return Ok(());
    };
    for index in 0..results.length().await? {
        if let Some(result) = results.item(index).await?
            && result.is_one_of(&["builtins:BaseException"]).await?
        {
            return Err(results.value(index).await?);
        }
    }
    Ok(())
}

/// The event that a forced restart sets.
async fn force_of<'a>(runner: &Live<'a>) -> Step<Live<'a>> {
    if let Some(force) = runner.child("_restart_force_event").await? {
        return Ok(force);
    }
    let force = runner.other(EVENT).part_of("", ()).await?;
    runner.set("_restart_force_event", &force).await?;
    Ok(force)
}

/// Waits for the event, but not longer than this. Returns whether it came.
async fn waited(event: &Live<'_>, seconds: f64) -> Step<bool> {
    let wait = event.later("wait", ()).await?;
    match event
        .other(WAIT_FOR)
        .call_named::<Value>("", [wait], json!({"timeout": seconds}))
        .await
    {
        Err(error) if error.is("builtins:TimeoutError") => Ok(false),
        done => done.map(|_| true),
    }
}

/// Waits until no work is open. `false` means that a forced restart came first. The time of the settings is only the
/// time between two warnings in the log.
async fn wait(runner: &Live<'_>) -> Step<bool> {
    let force = force_of(runner).await?;
    let is_forced = async || force.call::<bool>("is_set", ()).await;
    if is_idle(runner).await? || is_forced().await? {
        return Ok(!is_forced().await?);
    }
    let pause: Option<Value> = runner.known_field("_restart_after_turn_timeout").await?;
    let pause = pause.as_ref().and_then(number).unwrap_or_default();
    let work = open_work(runner).await?;
    tracing::info!(
        "Restart requested; waiting for idle while serving normally (warn after {pause:.0}s): {work}"
    );
    let turns = runner
        .other("gateway.restart_when_idle:asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let time = async || turns.call::<f64>("time", ()).await;
    let start = time().await?;
    let (mut next_warning, mut last_status) = (start + pause, 0.0);
    while !is_idle(runner).await? {
        let now = time().await?;
        if now >= next_warning {
            let work = open_work(runner).await?;
            let text = "Restart still waiting after %.0fs; live work is NOT interrupted (only a forced restart stops \
                        it). Waiting on: %s";
            let logger = runner.other("gateway.restart_when_idle:logger");
            logger
                .call::<Value>("warning", (text, now - start, work))
                .await?;
            next_warning = now + pause.max(STATUS_PAUSE);
        }
        if now - last_status >= STATUS_PAUSE {
            let failed = "restart wait: status mark failed";
            runner
                .call::<Value>("_scale_to_zero_status", ("draining", failed))
                .await?;
            last_status = now;
        }
        if waited(&force, PAUSE).await? {
            let work = open_work(runner).await?;
            tracing::warn!("Forced restart: stopping now and interrupting: {work}");
            return Ok(false);
        }
    }
    let seconds = time().await? - start;
    tracing::info!("Restart wait complete after {seconds:.1}s: gateway idle; restarting");
    Ok(true)
}

/// Who starts the gateway again: a small program, or the service manager.
async fn set_plan(
    runner: &Live<'_>,
    detached: impl Into<Value>,
    by_service: impl Into<Value>,
) -> Step<()> {
    runner.set("_restart_detached", detached.into()).await?;
    runner.set("_restart_via_service", by_service.into()).await
}

/// Starts the restart that waits for the end of all work. `false` means that one waits already.
async fn request(runner: &Live<'_>, detached: &Value, by_service: &Value) -> Step<bool> {
    if is_true(&runner.field("_restart_task_started").await?) {
        return Ok(false);
    }
    runner.set("_restart_requested", true).await?;
    set_plan(runner, detached.clone(), by_service.clone()).await?;
    runner.set("_restart_task_started", true).await?;
    force_of(runner).await?;
    let Some(work) = runner.callback(RUN, json!({"runner": runner}), &[]).await? else {
        return Ok(false);
    };
    // The task gets an empty context. With the one of the caller, the whole gateway would restart as the profile that
    // asked for it. The stop cancels the tasks in the background, so this one is not with them.
    let context = runner.other("contextvars:Context").part_of("", ()).await?;
    let start = runner.other("gateway.restart_when_idle:asyncio.create_task");
    let task = context
        .later("run", (start, work.later("", ()).await?))
        .await?;
    runner.set("_restart_task", task).await?;
    Ok(true)
}

/// Does the restart, and brings the gateway back when it does not work.
async fn run(runner: &Live<'_>) -> Step<()> {
    let mut has_begun = false;
    let error = match except(restart(runner, &mut has_begun).await) {
        Err(error) if error.class_name() == "CancelledError" => return Ok(()),
        done => match done? {
            Ok(()) => return Ok(()),
            Err(error) => error,
        },
    };
    let log = async |level: &str, text: &str| {
        log_error(runner, "gateway.restart_when_idle", level, text, &error).await
    };
    if is_stopping(runner).await? {
        if !has_begun {
            log(
                "warning",
                "Restart wait failed while the gateway was already stopping",
            )
            .await?;
        } else if !is_on(runner, "_stop_guard_entered").await? {
            let text = "Restart stop failed before its teardown began; the gateway stays draining with no shutdown \
                        watchdog and needs an external restart";
            log("error", text).await?;
        }
        return Ok(());
    }
    let text = "Restart failed before the gateway began stopping; still serving, and the next restart request will run";
    log("error", text).await?;
    if is_on(runner, "_detached_restart_helper_started").await? {
        tracing::warn!(
            "The detached restart helper launched for this restart still runs and will restart the gateway; this \
             process launches no second helper, so if that restart fails, a later detached /restart stops the gateway \
             without relaunching it"
        );
    }
    runner.set("_draining", false).await?;
    let asked = runner.child("_restart_command_source").await?;
    forget(runner).await?;
    runner.set("_restart_command_source", ()).await?;
    serve_again(runner, "restart failure: status restore failed").await?;
    if asked.is_some() {
        let home = runner
            .other("gateway.restart_when_idle:get_hermes_home")
            .part_of("", ())
            .await?;
        let note = home
            .part_of("__truediv__", [".restart_notify.json"])
            .await?;
        if let Err(error) = except(
            note.call_named::<Value>("unlink", (), json!({"missing_ok": true}))
                .await,
        )? {
            tracing::warn!(
                "Could not remove the failed /restart's notice: {}",
                error.text()
            );
        }
    }
    Ok(())
}

/// Takes back everything that a restart wrote into the gateway.
async fn forget(runner: &Live<'_>) -> Step<()> {
    runner.set("_restart_task_started", false).await?;
    runner.set("_restart_requested", false).await?;
    set_plan(runner, false, false).await?;
    runner.set("_restart_force_event", ()).await?;
    let before: Option<Tuple<(Value, Value)>> = runner
        .call("__dict__.pop", ("_budgets_before_force", ()))
        .await?;
    if let Some(Tuple {
        items: (answers, jobs),
        ..
    }) = before
    {
        runner.set("_restart_drain_timeout", answers).await?;
        runner.set("_cron_drain_timeout", jobs).await?;
    }
    Ok(())
}

/// Writes the usual status again. If the user stopped new work for another reason, that stays.
async fn serve_again(runner: &Live<'_>, failed: &str) -> Step<()> {
    if !is_on(runner, "_external_drain_active").await? {
        let state: Value = runner.call("_serving_state", ()).await?;
        runner
            .call::<Value>("_scale_to_zero_status", (state, failed))
            .await?;
    }
    Ok(())
}

async fn restart(runner: &Live<'_>, has_begun: &mut bool) -> Step<()> {
    let mut failures = 0;
    let mut settled = Vec::new();
    loop {
        let is_idle: bool = runner
            .function("gateway.restart_when_idle:await_idle", [runner])
            .await?;
        if !is_idle {
            runner.set("_draining", true).await?;
            stop_at_once(runner).await?;
            break;
        }
        if is_stopping(runner).await? {
            return Ok(());
        }
        let cut = runner
            .other("gateway.restart_when_idle:_try_idle_cutover")
            .make("", [runner])
            .await;
        let pause = match except(cut)? {
            Ok(Some(adapters)) => {
                for index in 0..adapters.length().await? {
                    settled.extend(adapters.item(index).await?);
                }
                break;
            }
            Ok(None) => PAUSE,
            Err(error) => {
                // The gateway goes on and tries again. An adapter that does not stop is no reason to lose messages.
                let pause = LONGEST_RETRY.min(FIRST_RETRY * f64::powi(2.0, failures));
                failures += 1;
                let name = error.class_name();
                tracing::warn!(
                    "Restart cutover barrier failed ({name}); still serving, retrying in {pause:.0}s"
                );
                tracing::debug!("Restart cutover barrier failure: {}", error.text());
                pause
            }
        };
        waited(&runner.part("_restart_force_event").await?, pause).await?;
    }
    // An update can change the plan while the restart waits, so the plan counts only now.
    let (detached, by_service): (Value, Value) = (
        runner.field("_restart_detached").await?,
        runner.field("_restart_via_service").await?,
    );
    if is_true(&detached) {
        let launch = except(
            runner
                .call::<Value>("_launch_detached_restart_command", ())
                .await,
        )?;
        if let Err(error) = &launch {
            tracing::error!(
                "Failed to launch detached gateway restart helper: {}",
                error.text()
            );
        }
        if launch.map_or(true, |launched| launched == false) {
            // Nobody would start the gateway again, so it does not stop.
            if !settled.is_empty() && !is_stopping(runner).await? {
                runner.set("_draining", false).await?;
                resume(runner, &settled).await?;
            }
            let text = "detached restart helper could not be started";
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
    }
    runner
        .function::<Value>("gateway.restart_when_idle:asyncio.sleep", [0.05])
        .await?;
    *has_begun = true;
    let how = json!({"restart": true, "detached_restart": detached, "service_restart": by_service});
    runner.call_named::<Value>("stop", (), how).await?;
    Ok(())
}

/// A forced restart gives the open answers no time.
async fn stop_at_once(runner: &Live<'_>) -> Step<()> {
    let items: (Value, Value) = (
        runner.field("_restart_drain_timeout").await?,
        runner.field("_cron_drain_timeout").await?,
    );
    runner
        .call::<Value>(
            "__dict__.setdefault",
            ("_budgets_before_force", Tuple { items }),
        )
        .await?;
    runner.set("_restart_drain_timeout", 0.0).await?;
    runner.set("_cron_drain_timeout", 0.0).await
}

/// An update does not come after all. Returns whether a restart is cancelled, and whether an older one waits again.
async fn cancel(runner: &Live<'_>) -> Step<(bool, bool)> {
    if !is_on(runner, "_restart_requested").await?
        || is_stopping(runner).await?
        || is_on(runner, "_draining").await?
    {
        return Ok((false, false));
    }
    let plan: Option<Tuple<(Value, Value)>> = runner
        .call("__dict__.pop", ("_adopted_restart_plan", ()))
        .await?;
    if let Some(Tuple {
        items: (detached, by_service),
        ..
    }) = plan
    {
        set_plan(runner, detached, by_service).await?;
        tracing::info!("Restored prior pending restart plan after update-pause cancel");
        return Ok((false, true));
    }
    if let Some(task) = runner.child("_restart_task").await?
        && !task.call::<bool>("done", ()).await?
    {
        task.call::<Value>("cancel", ()).await?;
    }
    runner.set("_restart_task", ()).await?;
    forget(runner).await?;
    serve_again(runner, "restart cancel: status restore failed").await?;
    tracing::info!("Cancelled pending restart-when-idle wait; gateway continues serving");
    Ok((true, false))
}
