//! The two endless works for the boards: the news for the chats, and the start of workers.

use serde_json::{Value, json};

use super::{board_module, common::section};
use crate::gateway::{
    access::{
        ask::{Done, except, must, variable},
        dictionary::Dictionary,
    },
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, is_word},
    },
    turn::tools::{CANCELLED, attributes, inside, or_nothing, sleep, tell},
};

const HANDLE: &str = "_kanban_dispatcher_lock_handle";
const OFF_LOOP: &str = "gateway.kanban_watchers:_to_thread_process_service";
const LOAD: &str = "hermes_cli.config:load_config";
const NEWS: &str =
    "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_notifier_watcher.<locals>.pass";
const WORK: &str =
    "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_dispatcher_watcher.<locals>.pass";
/// The time in seconds between two looks for old subscriptions.
const CLEAN: f64 = 3600.0;
/// So many passes without a new worker mean that something is wrong.
const BAD_PASSES: i64 = 6;
/// The time in seconds between two warnings about it.
const WARN: i64 = 300;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._owns_kanban_dispatcher_lock",
        |call| async {
            let run = Live::argument(call, "self");
            let [handle] = attributes(&run, [HANDLE]).await?;
            Ok(!handle.is_null())
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._release_kanban_dispatcher_lock",
        |call| async {
            let run = Live::argument(call, "self");
            let handle = run.child(HANDLE).await?;
            // The news must not take this program for the owner after it gave the lock away.
            run.set(HANDLE, Value::Null).await?;
            let release = run.other("gateway.kanban_watchers:_release_singleton_lock");
            tell(&release, "", [handle]).await
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._sleep_between_ticks",
        |call, interval: f64| async {
            let run = Live::argument(call, "self");
            let interval = interval.max(1.0);
            let mut slept = 0.0;
            // The end of the gateway never waits for the whole time.
            while slept < interval && run.is_on("_running").await? {
                sleep(&run, (interval - slept).min(1.0)).await?;
                slept += 1.0;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_notifier_watcher",
        |call, interval: Value| async { news(&Live::argument(call, "self"), &interval).await }
    ),
    flow!(NEWS, |call, profile: Value, clean_at: f64| async {
        let run = Live::argument(call, "self");
        let mut next = clean_at;
        if let Err(error) = except(news_pass(&run, profile, &mut next).await)? {
            tracing::warn!("kanban notifier tick failed: {}", error.text());
        }
        Ok(next)
    })
    .keeps(&["boards", "failures", "self"]),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_sub_op",
        |call, board: Value, op: String, sub: Dictionary, extra: Dictionary| async {
            let run = Live::argument(call, "self");
            let mut named = extra;
            for key in ["task_id", "platform", "chat_id"] {
                named.put(key, sub.value(key));
            }
            named.put("thread_id", or_nothing(&sub.value("thread_id")));
            let module = board_module(&run).await?;
            let work = async {
                let connect = run.other("hermes_cli.kanban_db_connect:connect");
                let open = connect
                    .part_of_named("", (), json!({"board": board}))
                    .await?;
                let step = run.other(&format!("hermes_cli.kanban_db_notify:{op}"));
                let done = step.make_named("", [&open], json!(named)).await;
                open.make("close", ()).await?;
                done.map(drop)
            };
            module.within("pin_first_board_resolution", (), work).await
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_advance",
        |call, sub: Value, cursor: Value, board: Value| async {
            let named = json!({"new_cursor": cursor});
            change(
                &Live::argument(call, "self"),
                (board, "advance_notify_cursor", sub),
                named,
            )
            .await
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_unsub",
        |call, sub: Value, board: Value| async {
            let run = Live::argument(call, "self");
            change(&run, (board, "remove_notify_sub", sub), json!({})).await
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_rewind",
        |call, sub: Value, claimed_cursor: Value, old_cursor: Value, board: Value| async {
            let named = json!({"claimed_cursor": claimed_cursor, "old_cursor": old_cursor});
            change(
                &Live::argument(call, "self"),
                (board, "rewind_notify_cursor", sub),
                named,
            )
            .await
        }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._deliver_kanban_artifacts",
        |call, chat_id: Value, event_payload: Value| async {
            let app = Live::argument(call, "adapter");
            let task = Live::optional(call, "task");
            super::files::send(&app, &chat_id, &event_payload, task).await
        }
    )
    .keeps(&["adapter", "metadata", "self", "task"]),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_dispatcher_boot",
        |call| async { boot(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.kanban_watchers:GatewayKanbanWatchersMixin._kanban_dispatcher_watcher",
        |call| async { work(&Live::argument(call, "self")).await }
    ),
    flow!(WORK, |call, bad: i64, warned: i64| async {
        let run = Live::argument(call, "self");
        let mut state = (bad, warned);
        match work_pass(&run, &mut state).await {
            Ok(()) => {}
            Err(error) if error.is(CANCELLED) => {
                tracing::debug!("kanban dispatcher: cancelled");
                tell(&run, "_release_kanban_dispatcher_lock", ()).await?;
                return Err(error);
            }
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                let text = error.text();
                tracing::error!("kanban dispatcher: unexpected watcher error: {text}");
            }
        }
        Ok(Tuple { items: state })
    })
    .keeps(&["dispatcher", "load_config", "self"]),
];

async fn change(run: &Live<'_>, what: (Value, &str, Value), named: Value) -> Done<()> {
    run.make_named("_kanban_sub_op", what, named)
        .await
        .map(drop)
}

/// The settings of the boards now.
async fn settings(near: &Live<'_>) -> Done<Dictionary> {
    let all = near.other(LOAD).make("", ()).await?;
    section(&must(all)?).await
}

/// Looks again and again for news of the tasks, and sends them to the chats that asked for them.
async fn news(run: &Live<'_>, interval: &Value) -> Done<()> {
    let settings = except(settings(run).await)?.unwrap_or_else(|error| {
        let text = error.text();
        tracing::warn!("kanban notifier: cannot load config ({text}); continuing enabled");
        Dictionary::default()
    });
    if !settings.named("notify_in_gateway").is_none_or(is_true) {
        tracing::info!("kanban notifier: disabled via config kanban.notify_in_gateway=false");
        return Ok(());
    }
    let Ok(boards) = except(board_module(run).await)? else {
        tracing::warn!("kanban notifier: kanban_db not importable; notifier disabled");
        return Ok(());
    };
    let failures = match run.child("_kanban_sub_fail_counts").await? {
        Some(failures) => failures,
        None => run.other("builtins:dict").part_of("", ()).await?,
    };
    run.set("_kanban_sub_fail_counts", &failures).await?;
    let [mut profile] = attributes(run, ["_kanban_notifier_profile"]).await?;
    if !is_true(&profile) {
        profile = run.call("_active_profile_name", ()).await?;
    }
    run.set("_kanban_notifier_profile", &profile).await?;
    // The apps get their connection first.
    sleep(run, 5).await?;
    let known = json!({"self": run, "boards": boards, "failures": failures, "profile": profile});
    let pass = must(run.callback(NEWS, known, &["clean_at"]).await?)?;
    let mut clean_at = 0.0;
    while run.is_on("_running").await? {
        // Each pass is a call of its own, so Python can forget its objects at the end of the pass.
        clean_at = pass.call("", [clean_at]).await?;
        tell(run, "_sleep_between_ticks", [interval]).await?;
    }
    Ok(())
}

async fn news_pass(run: &Live<'_>, profile: Value, clean_at: &mut f64) -> Done<()> {
    let clock = run.other("time:monotonic");
    let is_due = clock.call::<f64>("", ()).await? >= *clean_at;
    let mut days = 30;
    if is_due {
        *clean_at = clock.call::<f64>("", ()).await? + CLEAN;
        days = run
            .function("gateway.kanban_watchers:_gc_retention_days", ())
            .await?;
    }
    let args = (
        Object::name("gateway.kanban_watchers:_notifier_collect"),
        run,
        Object::argument("boards"),
    );
    let named = json!({"notifier_profile": profile, "gc_due": is_due, "gc_retention_days": days});
    let thread = run.other("asyncio:to_thread");
    let news = thread.part_of_named("", args, named).await?;
    let named = json!({
        "platform_cls": Object::name("gateway.config:Platform"),
        "sub_fail_counts": Object::argument("failures"),
    });
    for one in news.items().await? {
        let new = run.other("gateway.kanban_watchers:_KanbanNotification");
        let one = new.part_of_named("", (run, one), named.clone()).await?;
        tell(&one, "deliver", ()).await?;
    }
    Ok(())
}

type Boot<'a> = Tuple<(Object, Live<'a>, Value)>;

/// Everything that the start of workers needs. Nothing means that this gateway must not start any.
async fn boot<'a>(run: &Live<'a>) -> Done<Option<Boot<'a>>> {
    let wanted = variable(run, "HERMES_KANBAN_DISPATCH_IN_GATEWAY").await?;
    let wanted = wanted.unwrap_or_default();
    let wanted = strip(&wanted).to_lowercase();
    if ["0", "false", "no", "off"].contains(&wanted.as_str()) {
        tracing::info!("kanban dispatcher: disabled via HERMES_KANBAN_DISPATCH_IN_GATEWAY env");
        return Ok(None);
    }
    let settings = match except(settings(run).await)? {
        Ok(settings) => settings,
        Err(error) => {
            let text = error.text();
            tracing::warn!("kanban dispatcher: cannot load config ({text}); disabled");
            return Ok(None);
        }
    };
    if !settings.named("dispatch_in_gateway").is_none_or(is_true) {
        tracing::info!("kanban dispatcher: disabled via config kanban.dispatch_in_gateway=false");
        return Ok(None);
    }
    let Ok(boards) = except(board_module(run).await)? else {
        tracing::warn!("kanban dispatcher: kanban_db not importable; dispatcher disabled");
        return Ok(None);
    };
    run.set(HANDLE, Value::Null).await?;
    // All gateways of the computer share this folder, so only one of them gets the lock.
    let home = boards.part_of("kanban_home", ()).await?;
    let path = home
        .part_of("joinpath", ("kanban", ".dispatcher.lock"))
        .await?;
    let label: String = run.function("builtins:str", [&path]).await?;
    let take = run.other("gateway.kanban_watchers:_acquire_singleton_lock");
    let lock = take.part_of("", [path]).await?;
    let state: Value = lock.value(1).await?;
    if is_word(&state, "contended") {
        tracing::info!(
            "kanban dispatcher: another gateway already holds the dispatcher lock ({label}); this \
             gateway will NOT dispatch."
        );
        return Ok(None);
    }
    if is_word(&state, "held") {
        run.set(HANDLE, lock.item(0).await?).await?;
        tracing::info!("kanban dispatcher: holding singleton dispatcher lock ({label})");
    } else {
        tracing::warn!(
            "kanban dispatcher: advisory lock unavailable at {label}; proceeding on config control \
             alone."
        );
    }
    Ok(Some(Tuple {
        items: (Object::name(LOAD), boards, settings.into()),
    }))
}

/// Starts workers again and again.
async fn work(run: &Live<'_>) -> Done<()> {
    let Some(boot) = run.make("_kanban_dispatcher_boot", ()).await? else {
        return Ok(());
    };
    let load = must(boot.item(0).await?)?;
    let boards = must(boot.item(1).await?)?;
    let settings = run.other("gateway.kanban_watchers:_resolve_dispatcher_settings");
    let args = (inside_item(&boot, 2), &boards);
    let settings = settings.part_of("", args).await?;
    let interval: f64 = settings.field("interval").await?;
    // The apps get their connection first.
    sleep(run, 5).await?;
    let new = run.other("gateway.kanban_watchers:_KanbanDispatcher");
    let dispatcher = new.part_of("", (&boards, settings)).await?;
    tracing::info!("kanban dispatcher: embedded in gateway (interval={interval:.1}s)");
    let known = json!({"self": run, "load_config": load, "dispatcher": dispatcher});
    let pass = must(run.callback(WORK, known, &["bad", "warned"]).await?)?;
    let mut state = (0, 0);
    while run.is_on("_running").await? {
        let next: Tuple<(i64, i64)> = pass.call("", state).await?;
        state = next.items;
        tell(run, "_sleep_between_ticks", [interval]).await?;
    }
    tell(run, "_release_kanban_dispatcher_lock", ()).await
}

fn inside_item(of: &Live<'_>, place: usize) -> Value {
    crate::gateway::busy::made("operator:getitem", &(of, place))
}

/// One pass. `state` has the number of passes without a new worker, and the time of the last warning about it.
async fn work_pass(run: &Live<'_>, state: &mut (i64, i64)) -> Done<()> {
    let off_loop = run.other(OFF_LOOP);
    // It goes first, so a broken board cannot stop it.
    let ended = Object::name("hermes_cli.kanban_db_dispatch:reap_worker_zombies");
    match except(off_loop.call::<Vec<Value>>("", [ended]).await)? {
        Ok(ended) if ended.is_empty() => {}
        Ok(ended) => tracing::info!(
            "kanban dispatcher: reaped {} zombie worker(s), pids={}",
            ended.len(),
            str_of(&ended.into())
        ),
        Err(error) => {
            let text = error.text();
            tracing::error!("kanban dispatcher: zombie reaper failed: {text}");
        }
    }
    let may = run.other("gateway.kanban_watchers:_kanban_dispatch_allowed");
    if !may.says("", ()).await? {
        state.0 = 0;
        return Ok(());
    }
    let dispatcher = run.given("dispatcher");
    let load = run.given("load_config");
    // A person can switch this off while it runs, so each pass reads it again.
    let split = "gateway.kanban_watchers:_resolve_auto_decompose_settings";
    let split: Tuple<(bool, i64)> = run.function(split, [&load]).await?;
    let (is_wanted, count) = split.items;
    let step = |name: &str| inside(&dispatcher, name);
    off_loop.make("", (step("refresh_caps"), load)).await?;
    if is_wanted {
        off_loop
            .make("", (step("auto_decompose_tick"), count))
            .await?;
    }
    let results = off_loop.make("", [step("tick_once")]).await?;
    let has_started = run.other("gateway.kanban_watchers:_log_spawn_results");
    let has_started = has_started.says("", [&results]).await?;
    let is_waiting = off_loop.says("", [step("ready_nonempty")]).await?;
    state.0 = if is_waiting && !has_started {
        state.0 + 1
    } else {
        0
    };
    let now: f64 = run.function("time:time", ()).await?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the clock has far fewer seconds than this number can hold"
    )]
    let now = now as i64;
    if state.0 >= BAD_PASSES && now - state.1 >= WARN {
        warn(run, state.0, results).await?;
        state.1 = now;
    }
    Ok(())
}

/// Tasks wait, and no worker starts.
async fn warn(run: &Live<'_>, passes: i64, results: Option<Live<'_>>) -> Result<(), HermesError> {
    let mut all = Vec::new();
    if let Some(results) = results {
        for row in results.items().await? {
            all.push(row.item(1).await?);
        }
    }
    let why = "hermes_cli.kanban_db_dispatch:describe_suppression";
    let why: Value = run.function(why, [all]).await?;
    let why = if is_true(&why) {
        format!(" Last tick held back: {}.", str_of(&why))
    } else {
        String::new()
    };
    tracing::warn!(
        "kanban dispatcher stuck: ready queue non-empty for {passes} consecutive ticks but 0 \
         workers spawned.{why} Check profile health (venv, PATH, credentials) and `hermes kanban \
         list --status ready`."
    );
    Ok(())
}
