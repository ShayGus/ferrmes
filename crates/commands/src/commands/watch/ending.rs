//! The end of the older terminal server: a signal must not lose the messages of the open chats. The threads and the
//! timers that clean up while it runs start here too, each one time for the whole program.

use serde::de::IgnoredAny;
use serde_json::{Value, json};
use tracing::warn;

use super::{put, server, sessions_of_program};
use crate::{
    commands::step::{Step, each, except, is_a, log_error},
    rules::{HermesError, Rule, live::Live, macros::inner, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.session_reaper:_flush_sessions_before_exit",
        |call, budget_s: Option<f64>| async {
            save_all(&Live::name(call, "time:monotonic"), budget_s).await
        }
    ),
    inner!(SAVE, |call, budget: f64| async {
        save(
            &Live::argument(call, "sessions"),
            &Live::argument(call, "result"),
            budget,
        )
        .await
    }),
    inner!(
        "tui_gateway.session_reaper:_stop_turns_before_exit",
        |call, budget_s: Option<f64>| async {
            stop_turns(&Live::name(call, "time:monotonic"), budget_s).await
        }
    ),
    inner!(
        "tui_gateway.session_reaper:_handle_exit_flush_signal",
        |call| async {
            on_signal(
                &Live::argument(call, "signum"),
                Live::optional(call, "frame"),
            )
            .await
        }
    ),
    inner!(
        "tui_gateway.session_reaper:install_exit_flush_signal_handlers",
        |call| async { take_signals(&Live::name(call, "signal:signal")).await }
    ),
    inner!(
        "tui_gateway.session_reaper:_reaper_daemon_timer",
        |call, delay: Value, fail_log: Value, level: Value| async {
            let work = Live::argument(call, "fn");
            let known = json!({"fn": work, "fail_log": fail_log, "level": level});
            let run = work.callback(LATER, known, &[]).await?;
            let timer = work
                .other("threading:Timer")
                .part_of("", (delay, run))
                .await?;
            timer.set("daemon", true).await?;
            timer.call::<()>("start", ()).await
        }
    ),
    inner!(LATER, |call, fail_log: String, level: String| async {
        let work = Live::argument(call, "fn");
        let done = work.call::<IgnoredAny>("", ()).await;
        quiet(&work, done, &level, &fail_log).await
    }),
    inner!(
        "tui_gateway.session_reaper:_start_backend_heartbeat_refresher",
        |call| async { start_heartbeat(&Live::name(call, "threading:Event")).await }
    ),
    inner!(BEAT, |call| async {
        beat(&Live::argument(call, "stop_event")).await
    }),
    inner!(LAST_BEAT, |call| async {
        let stop = Live::argument(call, "stop_event");
        stop.call::<()>("set", ()).await?;
        except(forget(&stop).await).map(drop)
    }),
    inner!(
        "tui_gateway.session_reaper:_schedule_startup_orphan_sweep",
        |call| async { sweep_later(&Live::name(call, "threading:Timer")).await }
    ),
    inner!(
        "tui_gateway.session_reaper:_start_cache_expiry_compactor",
        |call| async { start_compactor(&Live::name(call, "time:sleep")).await }
    ),
    inner!(COMPACT, |call, every: Value| async {
        compact(&Live::name(call, "time:sleep"), &every).await
    }),
    inner!(
        "tui_gateway.change_watcher:_ensure_skin_watcher",
        |call| async { start_watcher(&Live::name(call, "time:sleep")).await }
    ),
    inner!(WATCH, |call| async {
        watch(&Live::name(call, "time:sleep")).await
    }),
];

const SERVER: &str = "tui_gateway.server";
const SAVE: &str = "tui_gateway.session_reaper:_flush_sessions_before_exit.<locals>._run";
const LATER: &str = "tui_gateway.session_reaper:_reaper_daemon_timer.<locals>._run";
const BEAT: &str = "tui_gateway.session_reaper:_start_backend_heartbeat_refresher.<locals>._loop";
const LAST_BEAT: &str =
    "tui_gateway.session_reaper:_start_backend_heartbeat_refresher.<locals>._atexit_clear";
const COMPACT: &str = "tui_gateway.session_reaper:_start_cache_expiry_compactor.<locals>._loop";
const WATCH: &str = "tui_gateway.change_watcher:_ensure_skin_watcher.<locals>._loop";

async fn now(any: &Live<'_>) -> Step<f64> {
    any.function("time:monotonic", ()).await
}

async fn number(any: &Live<'_>, name: &str) -> Step<f64> {
    server(any, name).field("").await
}

/// `except Exception:` with a line in the log.
async fn quiet<T>(any: &Live<'_>, done: Step<T>, level: &str, text: &str) -> Step<()> {
    match except(done)? {
        Ok(_) => Ok(()),
        Err(error) => log_error(any, SERVER, level, text, &error).await,
    }
}

/// Whether the caller is the first one. The name has `True` from now on.
async fn is_first(any: &Live<'_>, lock: &str, name: &str) -> Step<bool> {
    let look = async {
        if is_true(&server(any, name).field("").await?) {
            return Ok(false);
        }
        put(any, name, true).await?;
        Ok(true)
    };
    server(any, lock).hold("", look).await
}

/// Starts a thread that does not hold the end of the program.
async fn start(any: &Live<'_>, name: &str, work: Option<Live<'_>>) -> Step<()> {
    let named = json!({"target": work, "name": name, "daemon": true});
    let thread = any
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call("start", ()).await
}

/// Saves all open chats, also those that work now. A database that hangs must not hold the end of the program, so
/// another thread does it.
async fn save_all(any: &Live<'_>, longest: Option<f64>) -> Step<i64> {
    let longest = match longest {
        Some(longest) => longest.max(0.0),
        None => number(any, "_EXIT_FLUSH_BUDGET_S").await?,
    };
    if longest <= 0.0 {
        return Ok(0);
    }
    let result = any
        .other("builtins:dict")
        .part_of("", [json!({"flushed": 0})])
        .await?;
    let sessions = server(any, "_reaper_session_snapshot")
        .part_of("", ())
        .await?;
    let is_open = each(&server(any, "_session_has_pending_flush"), &sessions).await?;
    let is_open: Vec<Value> = is_open.field("").await?;
    let wanted = is_open.iter().filter(|is_open| is_true(is_open)).count();
    let known = json!({"budget": longest, "result": result, "sessions": sessions});
    let run = any.callback(SAVE, known, &[]).await?;
    let named = json!({"target": run, "daemon": true, "name": "hermes-exit-flush"});
    let thread = any
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call::<()>("start", ()).await?;
    thread.call::<()>("join", [longest]).await?;
    let saved: i64 = result.call("get", ["flushed"]).await?;
    if usize::try_from(saved).is_ok_and(|saved| saved < wanted) {
        warn!(
            "Exit flush persisted {saved} of {wanted} in-memory session transcript(s) within {longest:.1}s; the rest \
             may have been lost (HERMES_TUI_EXIT_FLUSH_BUDGET_S)"
        );
    }
    result.call("get", ["flushed"]).await
}

async fn save(sessions: &Live<'_>, result: &Live<'_>, longest: f64) -> Step<()> {
    let end = now(sessions).await? + longest;
    for index in 0..sessions.length().await? {
        if now(sessions).await? >= end {
            break;
        }
        let session = sessions.item(index).await?;
        let save = server(sessions, "_flush_session_messages");
        if is_true(&save.call("", [session]).await?) {
            let count: i64 = result.call("get", ["flushed"]).await?;
            result.put("", "flushed", count + 1).await?;
        }
    }
    Ok(())
}

/// Interrupts each answer, so that a tool that runs gets a result that the chat can keep. A command runs in a group of
/// its own and would live longer than the gateway. One that does not end after half of the time is killed.
async fn stop_turns(any: &Live<'_>, longest: Option<f64>) -> Step<()> {
    let mut threads = Vec::new();
    for (id, session) in sessions_of_program(any).await? {
        if !is_true(&session.call("get", ["running"]).await?) {
            continue;
        }
        let stop = server(any, "_interrupt_session_turn");
        except(stop.call::<IgnoredAny>("", (id, &session)).await)?.ok();
        if let Some(thread) = session.make("get", ["_run_thread"]).await? {
            let own = any
                .other("threading:current_thread")
                .part_of("", ())
                .await?;
            if !thread.same(&own).await? {
                threads.push(thread);
            }
        }
    }
    let longest = match longest {
        Some(longest) => longest.max(0.0),
        None => number(any, "_EXIT_TURN_SETTLE_S").await?,
    };
    let end = now(any).await? + longest;
    let wait = async |until: f64| {
        for thread in &threads {
            let rest = (until - now(any).await?).max(0.0);
            thread.call::<IgnoredAny>("join", [rest]).await?;
        }
        Step::Ok(())
    };
    wait(end - longest / 2.0).await?;
    let kill = any.other("terminal_backends.environment_foreground:kill_live_foreground_processes");
    kill.call_named::<IgnoredAny>("", (), json!({"now": true}))
        .await?;
    wait(end).await
}

/// Saves the chats, and then the handler from before goes on, for example the one that ends the web server.
async fn on_signal(signal: &Live<'_>, frame: Option<Live<'_>>) -> Step<()> {
    let before = server(signal, "_exit_flush_prev_handlers")
        .make("get", [signal])
        .await?;
    if let Some(before) = &before
        && before.same(&signal.other("signal:SIG_IGN")).await?
    {
        // The program goes on after this signal, so its answers must go on too.
        return Ok(());
    }
    for step in ["_flush_sessions_before_exit", "_stop_turns_before_exit"] {
        except(server(signal, step).call::<IgnoredAny>("", ()).await)?.ok();
    }
    if let Some(before) = before
        && signal.function("builtins:callable", [&before]).await?
    {
        return before
            .call::<IgnoredAny>("", (signal, frame))
            .await
            .map(drop);
    }
    // The program ends with this signal, so that the one who started it sees why.
    let end = async {
        let set = signal.other("signal:signal");
        set.call::<IgnoredAny>("", (signal, signal.other("signal:SIG_DFL")))
            .await?;
        let own: Value = signal.function("os:getpid", ()).await?;
        signal
            .function::<IgnoredAny>("os:kill", (own, signal))
            .await
    };
    match except(end.await)? {
        Ok(_) => Ok(()),
        Err(_) => {
            let number: i64 = signal.function("builtins:int", [signal]).await?;
            Err(HermesError::new("builtins:SystemExit", 128 + number))
        }
    }
}

/// The handlers for the end of the program. Python allows them only in the main thread. The web server saves them and
/// calls them after its own end.
async fn take_signals(set: &Live<'_>) -> Step<bool> {
    const IS_SET: &str = "_exit_flush_handlers_installed";
    if is_true(&server(set, IS_SET).field("").await?) {
        return Ok(true);
    }
    let own = set
        .other("threading:current_thread")
        .part_of("", ())
        .await?;
    let main = set.other("threading:main_thread").part_of("", ()).await?;
    if !own.same(&main).await? {
        return Ok(false);
    }
    let mut is_set = false;
    for name in ["SIGTERM", "SIGINT"] {
        let signal = set.other(&format!("signal:{name}"));
        let take = async {
            let before = set.other("signal:getsignal").make("", [&signal]).await?;
            let own = server(set, "_handle_exit_flush_signal");
            set.call::<IgnoredAny>("", (&signal, own)).await?;
            server(set, "_exit_flush_prev_handlers")
                .put("", &signal, before)
                .await
        };
        match take.await {
            Ok(()) => is_set = true,
            Err(error) => {
                let refused = [
                    "builtins:ValueError",
                    "builtins:OSError",
                    "builtins:RuntimeError",
                ];
                if !is_a(set, &error, &refused).await? {
                    return Err(error);
                }
            }
        }
    }
    put(set, IS_SET, is_set).await?;
    Ok(is_set)
}

/// The line of this program in the database says that its chats have an owner. The first one is there at once.
async fn start_heartbeat(any: &Live<'_>) -> Step<()> {
    if !is_first(
        any,
        "_heartbeat_refresher_lock",
        "_heartbeat_refresher_started",
    )
    .await?
    {
        return Ok(());
    }
    let first = server(any, "_refresh_backend_heartbeat")
        .call::<IgnoredAny>("", ())
        .await;
    quiet(
        any,
        first,
        "debug",
        "initial backend heartbeat write failed",
    )
    .await?;
    if number(any, "_HEARTBEAT_REFRESH_S").await? <= 0.0 {
        return Ok(());
    }
    let stop = any.part_of("", ()).await?;
    let known = json!({"stop_event": stop});
    let run = any.callback(BEAT, known.clone(), &[]).await?;
    let last = any.callback(LAST_BEAT, known, &[]).await?;
    any.function::<IgnoredAny>("atexit:register", [last])
        .await?;
    start(any, "hermes-gateway-heartbeat", run).await
}

async fn beat(stop: &Live<'_>) -> Step<()> {
    while !stop.call::<bool>("is_set", ()).await? {
        let done = server(stop, "_refresh_backend_heartbeat")
            .call::<IgnoredAny>("", ())
            .await;
        quiet(
            stop,
            done,
            "debug",
            "heartbeat refresh loop iteration failed",
        )
        .await?;
        let wait = number(stop, "_HEARTBEAT_REFRESH_S").await?;
        stop.call::<IgnoredAny>("wait", [wait]).await?;
    }
    Ok(())
}

/// Takes the line of this program out of the database.
async fn forget(any: &Live<'_>) -> Step<()> {
    let Some(database) = server(any, "_get_db").make("", ()).await? else {
        return Ok(());
    };
    let place = server(any, "_persistence_for")
        .open("", [database], json!({}))
        .await?;
    let work = async {
        let own: Value = server(any, "_backend_id_for_this_process")
            .call("", ())
            .await?;
        let store = place.object()?;
        store
            .call::<IgnoredAny>("maintenance.clear_backend_heartbeat", [own])
            .await
    };
    let done = work.await;
    place.leave(done).await.map(drop)
}

/// The chats of a gateway that died are closed a little after the start. So a client that connects again can take its
/// chat first.
async fn sweep_later(any: &Live<'_>) -> Step<()> {
    let wait = number(any, "_WS_ORPHAN_REAP_GRACE_S").await?;
    if wait <= 0.0
        || number(any, "_SESSION_TTL_S").await? <= 0.0
        || !is_true(
            &server(any, "_session_orphan_reaper_enabled")
                .call("", ())
                .await?,
        )
        || !is_first(
            any,
            "_startup_orphan_sweep_lock",
            "_startup_orphan_sweep_ran",
        )
        .await?
    {
        return Ok(());
    }
    let args = (
        wait,
        server(any, "_sweep_orphaned_session_rows"),
        "startup orphan session sweep failed",
    );
    let timer = server(any, "_reaper_daemon_timer");
    timer
        .call_named("", args, json!({"level": "warning"}))
        .await
}

async fn start_compactor(any: &Live<'_>) -> Step<()> {
    let every: Value = any
        .other("agent.prompt_cache_lifecycle:CHECK_INTERVAL_SECONDS")
        .field("")
        .await?;
    if !is_first(any, "_cache_expiry_lock", "_cache_expiry_started").await? {
        return Ok(());
    }
    let run = any.callback(COMPACT, json!({"every": every}), &[]).await?;
    let make = any.other("agent.memory_provider:spawn_context_thread");
    let named = json!({"name": "cache-expiry-compactor"});
    let thread = make.part_of_named("", [run], named).await?;
    thread.call("start", ()).await
}

/// Makes a chat shorter before the provider of the model forgets it.
async fn compact(sleep: &Live<'_>, every: &Value) -> Step<()> {
    loop {
        sleep.call::<IgnoredAny>("", [every]).await?;
        let done = server(sleep, "_cache_expiry_tick")
            .call::<IgnoredAny>("", ())
            .await;
        quiet(sleep, done, "debug", "cache-expiry tick failed").await?;
    }
}

/// Starts the one thread that looks for changes on the disk.
async fn start_watcher(any: &Live<'_>) -> Step<()> {
    const IS_STARTED: &str = "_skin_watcher_started";
    if is_true(&server(any, IS_STARTED).field("").await?) {
        return Ok(());
    }
    put(any, IS_STARTED, true).await?;
    // What is there now is no change. The start of the gateway can load the list of models before the first look.
    let models = async {
        let now = server(any, "_model_catalog_sig").make("", ()).await?;
        server(any, "_change_sigs")
            .put("", "model_catalog.changed", now)
            .await
    };
    if let Err(error) = models.await
        && !is_a(any, &error, &["builtins:OSError", "builtins:RuntimeError"]).await?
    {
        return Err(error);
    }
    server(any, "_note_skin_broadcast")
        .call::<IgnoredAny>("", ())
        .await?;
    let run = any.callback(WATCH, json!({}), &[]).await?;
    start(any, "hermes-change-watcher", run).await
}

/// All news for the clients come from this thread, so an error of one look must not end it.
async fn watch(sleep: &Live<'_>) -> Step<()> {
    let look = async |name: &str| server(sleep, name).call::<IgnoredAny>("", ()).await;
    loop {
        sleep.call::<IgnoredAny>("", [0.5]).await?;
        except(look("_broadcast_skin_if_changed").await)?.ok();
        look("_broadcast_watched_changes").await?;
        except(look("_wake_room_drivers").await)?.ok();
    }
}
