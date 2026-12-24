//! The end of a gateway that a client started and that nobody uses any more. It is `gateway/run_idle_exit.py` of
//! Hermes.
//!
//! Such a gateway has nobody who stops it. It ends after some minutes without clients, chat apps, timed jobs and other
//! work. A look that fails counts as work.

use std::{collections::BTreeSet, fs, path::PathBuf, time::Duration};

use rusqlite::{Connection, OpenFlags};
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    homes::as_path,
    objects::{is_on, pairs, things, values},
};
use crate::{
    access::settings::as_float,
    commands::step::{Step, except, log_error},
    python::{is_true, known_repr, str_of},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, Set, Truth, to_text},
    },
};

const MODULE: &str = "gateway.run_idle_exit";
const NOW: &str = "gateway.run_idle_exit:time.monotonic";
const CLOCK: &str = "gateway.run_idle_exit:time.monotonic()";
const USUAL: f64 = 600.0;
const HEAD: &str = "auto-started gateway idle";
/// The states of a task that the gateway must act on.
const DUE: &str =
    "SELECT 1 FROM tasks WHERE status IN ('scheduled', 'ready', 'running', 'review') LIMIT 1";
const LEAVE: &str = "gateway.run_idle_exit:unmanaged_idle_exit_watcher.<locals>.leave";
const WATCH: &str = "gateway.run_idle_exit:arm_unmanaged_idle_exit.<locals>.<lambda>";
const IS_PENDING: &str = "pm.environments_adopt:restart_pending";
const ONLY_SESSIONS: &str = "gateway.run_sessions_only:runner_sessions_only";
const OWNERS: &str = "gateway.session_authorities:all_authorities";

pub(super) const RULES: &[Rule] = &[
    // One client is there. The gateway does not end while it works for somebody.
    flow!("gateway.run_idle_exit:attached_client", |call| async {
        let runner = Live::argument(call, "runner");
        let note = runner.other("gateway.run_idle_exit:note_client_activity");
        note.call::<IgnoredAny>("", [&runner]).await?;
        let count: Option<i64> = runner.known_field("_idle_exit_clients").await?;
        runner
            .set("_idle_exit_clients", count.unwrap_or_default() + 1)
            .await?;
        let done = call.give::<IgnoredAny>(Value::Null).await;
        let count: i64 = runner.field("_idle_exit_clients").await?;
        runner.set("_idle_exit_clients", count - 1).await?;
        note.call::<IgnoredAny>("", [&runner]).await?;
        done.map(drop)
    }),
    flow!("gateway.run_idle_exit:idle_exit_seconds", |call| async {
        let near = Live::name(call, "gateway.run:_load_gateway_config");
        let settings: Value = near.call("", ()).await?;
        let value = settings
            .get("gateway")
            .and_then(|settings| settings.get("unmanaged_idle_exit_seconds"))
            .filter(|value| !value.is_null());
        let Some(value) = value else {
            return Ok(USUAL);
        };
        let Some(seconds) = as_float(value) else {
            let value = known_repr(value).unwrap_or_default();
            tracing::warn!(
                "gateway.unmanaged_idle_exit_seconds={value} is not a number; using {USUAL:.0}"
            );
            return Ok(USUAL);
        };
        Ok::<_, HermesError>(seconds.max(0.0))
    }),
    Rule::plain(
        "gateway.run_idle_exit:note_client_activity",
        &[CLOCK],
        |call| {
            let now: Value = call.need(CLOCK)?;
            Some(Answer::of(&())?.changes("runner._idle_exit_last_activity", now))
        },
    ),
    flow!("gateway.run_idle_exit:_messaging_busy", |call| async {
        let runner = Live::argument(call, "runner");
        let mut apps = Vec::new();
        for name in ["adapters", "_failed_platforms"] {
            if let Some(group) = runner.child(name).await? {
                apps.extend(values(&group).await?);
            }
        }
        for name in ["_profile_adapters", "_profile_failed_platforms"] {
            let Some(groups) = runner.child(name).await? else {
                continue;
            };
            for (_, group) in pairs(&groups).await? {
                if let Some(group) = group {
                    apps.extend(values(&group).await?);
                }
            }
        }
        let settings = runner.child("config").await?;
        let is_quiet: Value = runner.function(ONLY_SESSIONS, [&runner]).await?;
        // Such a gateway never connects the chat apps in its settings.
        if let Some(settings) = settings.filter(|_| !is_true(&is_quiet)) {
            for (app, about) in pairs(&settings.part("platforms").await?).await? {
                if let Some(about) = about
                    && is_on(&about, "enabled").await?
                {
                    apps.push(app);
                }
            }
        }
        let names: BTreeSet<_> = apps.iter().filter_map(app_name).collect();
        let names: Vec<Value> = names.into_iter().map(Into::into).collect();
        let busy = known_repr(&names.into()).filter(|names| names != "[]");
        Ok::<_, HermesError>(busy.map(|names| format!("messaging {names}")))
    }),
    flow!("gateway.run_idle_exit:_served_homes", |call| async {
        let runner = Live::argument(call, "runner");
        let mut homes = BTreeSet::new();
        for owner in things(&runner.other(OWNERS).part_of("", [&runner]).await?).await? {
            homes.insert(PathBuf::from(owner.field::<String>("profile_id").await?));
        }
        let settings: Option<Live<'_>> = runner.child("config").await?;
        let served = runner.other("gateway.run:_cron_tick_profile_homes");
        for profile in things(&served.part_of("", [settings]).await?).await? {
            homes.insert(path_of(profile.value(1).await?)?);
        }
        Ok::<_, HermesError>(homes.into_iter().map(as_path).collect::<Vec<_>>())
    }),
    flow!("gateway.run_idle_exit:_cron_busy", |call,
                                               homes: Items<
        HermesPath,
    >| async {
        let near = Live::name(call, "cron.scheduler:get_running_job_ids");
        if near.part_of("", ()).await?.is_true().await? {
            return Ok(Some("cron job running".to_owned()));
        }
        for home in homes.0 {
            if !home.path.join("cron/jobs.json").exists() {
                continue;
            }
            let scope = near.other("cron.jobs:use_cron_store");
            let read = near.other("cron.jobs:load_jobs");
            let jobs = scope
                .within("", [&home], async { read.part_of("", ()).await })
                .await?;
            for job in things(&jobs).await? {
                let can_run: Value = near.function("cron.jobs:is_job_runnable", [&job]).await?;
                if is_true(&can_run)
                    && !is_true(&near.function("cron.jobs:is_terminal_job", [&job]).await?)
                {
                    let home = home.path.display();
                    return Ok(Some(format!("cron jobs scheduled in {home}")));
                }
            }
        }
        Ok::<_, HermesError>(None)
    }),
    flow!("gateway.run_idle_exit:_kanban_busy", |call| async {
        let near = Live::name(call, "hermes_cli.kanban_db:kanban_db_path");
        let boards: Vec<Value> = near
            .other("hermes_cli.kanban_db:list_boards")
            .call_named("", (), json!({"include_archived": false}))
            .await?;
        for board in boards {
            let name = board.get("slug").cloned().unwrap_or_default();
            let file: HermesPath = near.call_named("", (), json!({"board": name})).await?;
            if !file.path.exists() {
                continue;
            }
            let has_work = tokio::task::spawn_blocking(move || has_work(&file.path)).await;
            let has_work = has_work
                .unwrap_or(Ok(true))
                .map_err(|error| HermesError::new("sqlite3:OperationalError", error.to_string()))?;
            if has_work {
                return Ok(Some(format!("kanban work on board {}", str_of(&name))));
            }
        }
        Ok::<_, HermesError>(None)
    }),
    flow!("gateway.run_idle_exit:_ledger_busy", |call| async {
        let runner = Live::argument(call, "runner");
        for owner in things(&runner.other(OWNERS).part_of("", [&runner]).await?).await? {
            let store = "gateway.session_persistence:authority_persistence";
            let store = runner.made_by(store, [&owner]).await?;
            let home = str_of(&owner.field("profile_id").await?);
            let Some(store) = store else {
                let text = format!("no storage handle for {home}");
                return Err(HermesError::new(
                    "persistence.core.errors:StoreUnavailable",
                    text,
                ));
            };
            let open = Set {
                items: vec!["queued", "started"],
                is_frozen: true,
            };
            let is_busy: Value = store
                .call_named("admissions.has_pending", (), json!({"statuses": open}))
                .await?;
            if is_true(&is_busy) {
                return Ok(Some(format!("admissions pending in {home}")));
            }
            let is_busy: Value = store.call("worker_executions.has_live_worker", ()).await?;
            if is_true(&is_busy) {
                return Ok(Some(format!("managed worker live in {home}")));
            }
            if let Some(rooms) = owner.child("hosted_room_service").await? {
                let rooms: Value = rooms.call("status", ()).await?;
                let is_busy = |name| rooms.get(name).is_some_and(is_true);
                if is_busy("current_tasks") || is_busy("leased_rooms") {
                    return Ok(Some(format!("hosted-room work in {home}")));
                }
            }
        }
        Ok::<_, HermesError>(None)
    }),
    flow!("gateway.run_idle_exit:_profile_start_busy", |call| async {
        let runner = Live::argument(call, "runner");
        let Some(owners) = runner.child("session_authorities").await? else {
            return Ok(None);
        };
        // The messages of a profile that starts wait in its store, and nobody can look there yet.
        let homes = owners.part_of("starting_homes", ()).await?;
        let home = values(&homes).await?.into_iter().next();
        Ok::<_, HermesError>(home.map(|home| {
            let home = to_text(&home).unwrap_or_else(|| str_of(&home));
            format!("profile starting in {home}")
        }))
    }),
    flow!("gateway.run_idle_exit:_store_gates_busy", |call,
                                                      homes: Items<
        HermesPath,
    >| async {
        const GATES: [(&str, &str); 3] = [
            (
                "heartbeat",
                "gateway.run_idle_gates:profile_has_active_heartbeat",
            ),
            ("loop", "gateway.run_idle_gates:profile_has_active_loop"),
            (
                "handoff",
                "gateway.run_idle_gates:profile_has_pending_handoff",
            ),
        ];
        let near = Live::name(call, MODULE);
        for home in homes.0 {
            for (label, gate) in GATES {
                if is_true(&near.function(gate, [&home]).await?) {
                    let home = home.path.display();
                    return Ok(Some(format!("active {label} in {home}")));
                }
            }
        }
        Ok::<_, HermesError>(None)
    }),
    flow!("gateway.run_idle_exit:_attaching", |call| async {
        let runner = Live::argument(call, "runner");
        match runner.child("session_ticket_store").await? {
            Some(tickets) => tickets.call("outstanding", ()).await,
            None => Ok::<_, HermesError>(Value::from(false)),
        }
    }),
    flow!(
        "gateway.run_idle_exit:_client_busy",
        |call, window: f64| async {
            let runner = Live::argument(call, "runner");
            let clients: Option<Value> = runner.known_field("_idle_exit_clients").await?;
            if let Some(clients) = clients.filter(is_true) {
                return Ok(Some(format!("{} client(s) attached", str_of(&clients))));
            }
            if attaches(&runner).await? {
                return Ok(Some("client attaching".to_owned()));
            }
            let last: Option<f64> = runner.known_field("_idle_exit_last_activity").await?;
            let quiet = time(&runner).await? - last.unwrap_or_default();
            Ok::<_, HermesError>(
                (quiet < window).then(|| format!("client activity {quiet:.0}s ago")),
            )
        }
    ),
    flow!(
        "gateway.run_idle_exit:busy_reason",
        |call, window: Value, count_clients: Truth| async {
            let runner = Live::argument(call, "runner");
            match except(reason(&runner, &window, count_clients.0).await)? {
                Ok(reason) => Ok(reason),
                Err(error) => {
                    let name = "storage_user_copy:error_type_name";
                    let name: String = runner.function(name, [&error]).await?;
                    let text = "idle-exit probe failed; staying up";
                    log_error(&runner, MODULE, "debug", text, &error).await?;
                    Ok::<_, HermesError>(Some(format!("idle probe failed ({name})")))
                }
            }
        }
    ),
    flow!(
        "gateway.run_idle_exit:_begin_idle_exit",
        |call, window: f64, restart: Option<String>| async {
            let runner = Live::argument(call, "runner");
            runner.set("_draining", true).await?;
            let about =
                json!({"state": "draining", "capabilities": [], "drain_reason": "idle_exit"});
            runner
                .call_named::<Value>("session_runtime_descriptor.update", (), about)
                .await?;
            let reason = match restart.filter(|restart| !restart.is_empty()) {
                Some(restart) => format!("{HEAD}; restarting to load {restart}"),
                None => format!("{HEAD} for {window:.0}s (gateway.unmanaged_idle_exit_seconds)"),
            };
            runner.set("_exit_reason", &reason).await?;
            tracing::info!("Exiting: {reason}; the next client starts a fresh gateway");
            let stop = runner.later("stop", ()).await?;
            let start = runner.other("gateway.run_idle_exit:asyncio.ensure_future");
            let task = start.later("", [stop]).await?;
            runner.set("_idle_exit_stop_task", task).await
        }
    ),
    flow!(
        "gateway.run_idle_exit:_sleep_unless_restart_pending",
        |call, interval: f64| async {
            let near = Live::name(call, NOW);
            let end = time(&near).await? + interval;
            loop {
                let left = end - time(&near).await?;
                let sleep = "gateway.run_idle_exit:asyncio.sleep";
                near.function::<Value>(sleep, [left.clamp(0.0, 1.0)])
                    .await?;
                let is_pending: Value = near.function(IS_PENDING, ()).await?;
                if is_true(&is_pending) || time(&near).await? >= end {
                    return Ok::<_, HermesError>(());
                }
            }
        }
    ),
    flow!(
        "gateway.run_idle_exit:_retired_for_restart",
        |call, window: Value| async {
            let runner = Live::argument(call, "runner");
            let restart: Value = runner.function(IS_PENDING, ()).await?;
            if !is_true(&restart) {
                return Ok(false);
            }
            if is_busy_aside(&runner, &window, false).await? {
                return Ok(false);
            }
            leave(&runner, &window, restart).await
        }
    ),
    // One step for the event loop of Python: no message can come between the last look and the end.
    inner!(LEAVE, |call, window: Value, restart: Value| async {
        let runner = Live::argument(call, "runner");
        let how = json!({"window": window, "count_clients": restart.is_null()});
        let reason: Value = runner
            .other("gateway.run_idle_exit:busy_reason")
            .call_named("", [&runner], how)
            .await?;
        if !reason.is_null() {
            return Ok(false);
        }
        runner
            .other("gateway.run_idle_exit:_begin_idle_exit")
            .call_named::<Value>("", (&runner, window), json!({"restart": restart}))
            .await?;
        Ok::<_, HermesError>(true)
    }),
    flow!(
        "gateway.run_idle_exit:unmanaged_idle_exit_watcher",
        |call| async { watch(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.run_idle_exit:arm_unmanaged_idle_exit",
        |call| async {
            let runner = Live::argument(call, "runner");
            let supervisor: String = runner
                .function("gateway.control_socket:_detect_supervisor", ())
                .await?;
            if supervisor != "manual" {
                tracing::info!(
                    "Auto-started gateway idle exit not armed: supervised by {supervisor}"
                );
                return Ok(false);
            }
            let note = "gateway.run_idle_exit:note_client_activity";
            runner.function::<Value>(note, [&runner]).await?;
            let watch = runner
                .callback(WATCH, json!({"runner": runner}), &[])
                .await?;
            runner
                .make("_spawn_supervised", (watch, "unmanaged_idle_exit_watcher"))
                .await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(WATCH, |call| async {
        let runner = Live::argument(call, "runner");
        let watch = "gateway.run_idle_exit:unmanaged_idle_exit_watcher";
        runner.function::<Value>(watch, [&runner]).await
    }),
];

/// The name of a chat app. The app `local` never keeps the gateway.
fn app_name(app: &Value) -> Option<String> {
    let member = app.get("v").filter(|_| app.get("$enum").is_some());
    match member {
        Some(name) if name == "local" => None,
        Some(name) => to_text(name),
        None => Some(str_of(app)),
    }
}

fn path_of(home: Value) -> Step<PathBuf> {
    let error = |_| HermesError::new("builtins:TypeError", "the home of a profile is no path");
    let super::homes::AnyPath(path) = serde_json::from_value(home).map_err(error)?;
    Ok(path)
}

/// Whether a board has a task that the gateway must act on.
fn has_work(file: &std::path::Path) -> rusqlite::Result<bool> {
    let file = fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    let base = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    base.busy_timeout(Duration::from_secs(2))?;
    base.prepare(DUE)?.exists([])
}

async fn time(near: &Live<'_>) -> Step<f64> {
    near.function(NOW, ()).await
}

async fn attaches(runner: &Live<'_>) -> Step<bool> {
    let attaches: Value = runner
        .function("gateway.run_idle_exit:_attaching", [runner])
        .await?;
    Ok(is_true(&attaches))
}

/// Why the gateway must stay. A client keeps it, but not when the gateway only waits for a restart.
async fn reason(runner: &Live<'_>, window: &Value, counts_clients: bool) -> Step<Option<String>> {
    let some = |text: &str| Ok(Some(text.to_owned()));
    if counts_clients {
        let busy = "gateway.run_idle_exit:_client_busy";
        let busy: Option<String> = runner.function(busy, (runner, window)).await?;
        if busy.is_some() {
            return Ok(busy);
        }
    } else if attaches(runner).await? {
        return some("client attaching");
    }
    if is_on(runner, "_draining").await? || !is_on(runner, "_running").await? {
        return some("already stopping");
    }
    if is_true(&runner.call("_active_work_count", ()).await?) {
        return some("agent work in flight");
    }
    let has_more = "_scale_to_zero_has_live_background_work";
    if is_true(&runner.call(has_more, ()).await?) {
        return some("background work in flight");
    }
    let homes = "gateway.run_idle_exit:_served_homes";
    let homes: Value = runner.function(homes, [runner]).await?;
    for look in ["_messaging_busy", "_ledger_busy", "_profile_start_busy"] {
        let look = format!("gateway.run_idle_exit:{look}");
        let busy: Option<String> = runner.function(&look, [runner]).await?;
        if busy.is_some() {
            return Ok(busy);
        }
    }
    let is_quiet: Value = runner.function(ONLY_SESSIONS, [runner]).await?;
    let timed = if is_true(&is_quiet) {
        json!([])
    } else {
        homes.clone()
    };
    let busy: Option<String> = runner
        .function("gateway.run_idle_exit:_cron_busy", [timed])
        .await?;
    if busy.is_some() {
        return Ok(busy);
    }
    let busy: Option<String> = runner
        .function("gateway.run_idle_exit:_kanban_busy", ())
        .await?;
    if busy.is_some() {
        return Ok(busy);
    }
    runner
        .function("gateway.run_idle_exit:_store_gates_busy", [homes])
        .await
}

/// The same look beside the event loop, because it reads the disk.
async fn is_busy_aside(runner: &Live<'_>, window: &Value, counts_clients: bool) -> Step<bool> {
    let look = runner.other("gateway.run_idle_exit:busy_reason");
    let mut how = json!({"window": window});
    if !counts_clients {
        how["count_clients"] = false.into();
    }
    let reason: Value = runner
        .other("gateway.run_idle_exit:asyncio.to_thread")
        .call_named("", (look, runner), how)
        .await?;
    Ok(!reason.is_null())
}

/// Ends the gateway if nothing needs it. Returns whether it ends.
async fn leave(runner: &Live<'_>, window: &Value, restart: Value) -> Step<bool> {
    let known = json!({"runner": runner, "window": window, "restart": restart});
    let leave = runner.callback(LEAVE, known, &[]).await?;
    match leave {
        Some(leave) => leave.call("", ()).await,
        None => Ok(false),
    }
}

async fn watch(runner: &Live<'_>) -> Step<()> {
    let seconds = async || {
        let seconds = "gateway.run_idle_exit:idle_exit_seconds";
        runner.function::<f64>(seconds, [runner]).await
    };
    let window = seconds().await?;
    if window <= 0.0 {
        tracing::info!(
            "Auto-started gateway idle exit disabled (gateway.unmanaged_idle_exit_seconds=0)"
        );
        return Ok(());
    }
    tracing::info!(
        "Auto-started gateway: exits after {window:.0}s with no clients, adapters, cron/kanban work or admissions \
         (gateway.unmanaged_idle_exit_seconds)"
    );
    let interval = (window / 4.0).clamp(0.5, 30.0);
    let mut since = None;
    while is_on(runner, "_running").await? && !is_on(runner, "_draining").await? {
        let sleep = "gateway.run_idle_exit:_sleep_unless_restart_pending";
        runner.function::<Value>(sleep, [interval]).await?;
        let window = seconds().await?;
        if window <= 0.0 {
            since = None;
            continue;
        }
        let retired = "gateway.run_idle_exit:_retired_for_restart";
        if runner.function(retired, (runner, window)).await? {
            return Ok(());
        }
        let given = window.into();
        if is_busy_aside(runner, &given, true).await? {
            since = None;
            continue;
        }
        let first = match since {
            Some(first) => first,
            None => time(runner).await?,
        };
        since = Some(first);
        // Two quiet looks one after the other, so that a message that is just being saved is not lost.
        if time(runner).await? - first < interval && window > interval {
            continue;
        }
        if leave(runner, &given, Value::Null).await? {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_app_never_keeps_the_gateway() {
        let member = |name: &str| json!({"$enum": "gateway.config:Platform", "v": name});
        assert_eq!(app_name(&member("local")), None);
        assert_eq!(app_name(&member("slack")).as_deref(), Some("slack"));
        assert_eq!(app_name(&json!("local")).as_deref(), Some("local"));
    }
}
