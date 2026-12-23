//! Which session has a turn now. A session has a guard while its turn runs, and a task that does the work. A second
//! message for the same session must never start a second turn next to the first one.

use serde_json::{Value, json};

use super::{Result, are_same, caught, is_cancelled, is_true, shown, tag};
use crate::gateway::rules::{Rule, live::Live};

const GUARDS: &str = "_active_sessions";
const TASKS: &str = "_session_tasks";
const PENDING: &str = "_pending_messages";
const REPEATS: &str = "_requeue_counts";
const ALL_TASKS: &str = "_background_tasks";
const ENDED: &str = "_expected_cancelled_tasks";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._release_session_guard",
        &[],
        |call, session_key: Value| async {
            let guards = Live::argument(call, "self").part(GUARDS).await?;
            let Some(guard) = guards.make("get", [&session_key]).await? else {
                return Ok(());
            };
            if let Some(own) = Live::optional(call, "guard")
                && !guard.same(&own).await?
            {
                return Ok(());
            }
            guards.run("__delitem__", [session_key]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._session_task_is_stale",
        &[],
        |call, session_key: Value| async {
            let tasks = Live::argument(call, "self").part(TASKS).await?;
            match tasks.later("get", [session_key]).await? {
                Some(task) => match task.child("done").await? {
                    Some(done) => done.says("", ()).await,
                    None => Ok(false),
                },
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._heal_stale_session_lock",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let guards = this.part(GUARDS).await?;
            let Some(guard) = guards.make("get", [&session_key]).await? else {
                return Ok(false);
            };
            let is_command = "gateway.platforms.base_session_command:command_in_flight";
            if !this.says("_session_task_is_stale", [&session_key]).await?
                || this.other(is_command).says("", [guard]).await?
            {
                return Ok(false);
            }
            let (tag, session) = (tag(&this).await?, shown(&session_key));
            tracing::warn!(
                "{tag} Healing stale session lock for {session} (owner task done/absent)"
            );
            for field in [GUARDS, PENDING, REPEATS, TASKS] {
                forget(&this, field, &session_key).await?;
            }
            this.run("_discard_text_debounce", [session_key]).await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._start_session_processing",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let guard = match Live::optional(call, "interrupt_event") {
                Some(guard) => guard,
                None => this.other("asyncio:Event").part_of("", ()).await?,
            };
            let guards = this.part(GUARDS).await?;
            guards.run("__setitem__", (&session_key, &guard)).await?;
            let work = (this.given("event"), &session_key);
            let work = this.later("_process_message_background", work).await?;
            let start = this.other("asyncio:create_task");
            let task = start.later("", [work]).await?;
            let task = (&session_key, task);
            if this.says("_track_session_task", task).await? {
                return Ok(true);
            }
            forget(&this, TASKS, &session_key).await?;
            let own = json!({"guard": guard});
            this.run_named("_release_session_guard", [session_key], own)
                .await?;
            Ok(false)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._track_session_task",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let task = this.given("task");
            let tasks = this.part(TASKS).await?;
            tasks.run("__setitem__", (session_key, &task)).await?;
            let all = this.part(ALL_TASKS).await?;
            match all.run("add", [&task]).await {
                // A test can put another thing in the place of the task.
                Err(error) if error.is("builtins:TypeError") => return Ok(false),
                done => done?,
            }
            if task.child("add_done_callback").await?.is_some() {
                for tasks in [ALL_TASKS, ENDED] {
                    let forget = this.part(tasks).await?.part("discard").await?;
                    task.run("add_done_callback", [forget]).await?;
                }
            }
            Ok(true)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.cancel_session_processing",
        &[],
        |call, session_key: Value, release_guard: bool, discard_pending: bool| async {
            let this = Live::argument(call, "self");
            forget(&this, REPEATS, &session_key).await?;
            let tasks = this.part(TASKS).await?;
            let task = tasks.later("pop", (&session_key, ())).await?;
            if let Some(task) = task
                && !task.says("done", ()).await?
            {
                end_task(&this, &task, &shown(&session_key)).await?;
            }
            if discard_pending {
                forget(&this, PENDING, &session_key).await?;
                this.run("_discard_text_debounce", [&session_key]).await?;
            }
            if release_guard {
                this.run("_release_session_guard", [session_key]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._drain_pending_after_session_command",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            this.run("_flush_text_debounce_now", [&session_key]).await?;
            let pending = this.part(PENDING).await?;
            let event = pending.make("pop", (&session_key, ())).await?;
            let own = json!({"guard": this.given("command_guard")});
            this.run_named("_release_session_guard", [&session_key], own)
                .await?;
            if let Some(event) = event {
                this.run("_start_session_processing", (event, session_key))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._dispatch_active_session_command",
        &[],
        |call, session_key: Value, cmd: Value| async {
            let this = Live::argument(call, "self");
            let run = "gateway.platforms.base_session_command:dispatch_active_session_command";
            let args = (&this, this.given("event"), session_key, cmd);
            this.other(run).run("", args).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._finish_session_task",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            finish(&this, session_key, &this.given("interrupt_event")).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._requeue_backoff_delay",
        &[],
        |call, session_key: Value| async {
            repeat_delay(&Live::argument(call, "self"), session_key).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._spawn_drain_task",
        &[],
        |call, session_key: Value, delay: Value| async {
            let this = Live::argument(call, "self");
            this.run("_clear_session_guard", [&session_key]).await?;
            // `/stop` can put another guard here while the task waits.
            let guards = this.part(GUARDS).await?;
            let guard = guards.make("get", [&session_key]).await?;
            let work = (this.given("pending_event"), &session_key, delay, guard);
            let work = this.later("_drain_after", work).await?;
            let start = this.other("asyncio:create_task");
            let task = start.later("", [work]).await?;
            this.run("_track_session_task", (session_key, task)).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._drain_after",
        &[],
        |call, session_key: Value, delay: f64| async {
            let this = Live::argument(call, "self");
            let mut event = this.given("pending_event");
            if delay > 0.0 {
                this.other("asyncio:sleep").run("", [delay]).await?;
                this.run("_flush_text_debounce_now", [&session_key]).await?;
                let pending = this.part(PENDING).await?;
                let Some(waiting) = pending.make("pop", (&session_key, ())).await? else {
                    let own = (session_key, this.given("guard"));
                    return this.run("_cleanup_finished_session_task", own).await;
                };
                event = waiting;
            }
            this.run("_process_message_background", (event, session_key))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._clear_session_guard",
        &[],
        |call, session_key: Value| async {
            let guards = Live::argument(call, "self").part(GUARDS).await?;
            match guards.make("get", [session_key]).await? {
                Some(guard) => guard.run("clear", ()).await,
                None => Ok(()),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._cleanup_finished_session_task",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let own = json!({"guard": this.given("interrupt_event")});
            this.run_named("_release_session_guard", [&session_key], own)
                .await?;
            // When another guard is there, the ended task stays in the list. The next message then sees that nothing
            // runs behind this guard.
            let guards = this.part(GUARDS).await?;
            if !guards.says("__contains__", [&session_key]).await? {
                forget(&this, TASKS, &session_key).await?;
                forget(&this, REPEATS, &session_key).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.cancel_background_tasks",
        &[],
        |call| async { end_all(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.has_pending_interrupt",
        &[],
        |call, session_key: Value| async {
            let guards = Live::argument(call, "self").part(GUARDS).await?;
            match guards.make("get", [session_key]).await? {
                Some(guard) => guard.says("is_set", ()).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.get_pending_message",
        &[],
        |call, session_key: Value| async {
            let pending = Live::argument(call, "self").part(PENDING).await?;
            pending.make("pop", (session_key, ())).await
        }
    ),
];

/// Takes the session out of one of the lists.
async fn forget(this: &Live<'_>, list: &str, key: &Value) -> Result<()> {
    let list = this.part(list).await?;
    // The thing can be a task, so nothing waits for it.
    list.later("pop", (key, ())).await.map(drop)
}

/// Cancels the turn of a session. A turn that does not end in five seconds ends alone.
async fn end_task(this: &Live<'_>, task: &Live<'_>, session: &str) -> Result<()> {
    let tag = tag(this).await?;
    tracing::debug!("{tag} Cancelling active processing for session {session}");
    this.part(ENDED).await?.run("add", [task]).await?;
    task.run("cancel", ()).await?;
    let end = this.other("asyncio:shield").later("", [task]).await?;
    let wait = this.other("asyncio:wait_for");
    match wait.run_named("", [end], json!({"timeout": 5.0})).await {
        Err(error) if is_cancelled(&error) => {}
        Err(error) if error.is("builtins:TimeoutError") => tracing::warn!(
            "{tag} Cancelled task for {session} did not exit within 5s; unblocking dispatch and letting the task \
             unwind in the background"
        ),
        done => {
            if caught(done)?.is_err() {
                tracing::debug!("{tag} Session cancellation raised while unwinding {session}");
            }
        }
    }
    Ok(())
}

/// The end of a turn. A message that came during the end starts the next turn.
async fn finish(this: &Live<'_>, key: Value, guard: &Live<'_>) -> Result<()> {
    let pending = this.part(PENDING).await?;
    let late = pending.make("pop", (&key, ())).await?;
    let own = this.other("asyncio:current_task").later("", ()).await?;
    let owner = this.part(TASKS).await?.later("get", [&key]).await?;
    let is_own = are_same(owner.as_ref(), own.as_ref()).await?;
    if let Some(late) = late {
        if owner.is_some() && !is_own {
            // Another task has the session already and takes this message too.
            return pending.run("__setitem__", (key, late)).await;
        }
        let tag = tag(this).await?;
        tracing::debug!("{tag} Late-arrival pending message during cleanup — spawning drain task");
        return this.run("_spawn_drain_task", (late, key)).await;
    }
    if own.is_some() && is_own {
        let own = (key, guard);
        this.run("_cleanup_finished_session_task", own).await?;
    }
    Ok(())
}

/// How long a message waits when the turn put exactly this message back, because the session works somewhere else.
async fn repeat_delay(this: &Live<'_>, key: Value) -> Result<f64> {
    let (waiting, done) = (this.given("pending_event"), this.given("dispatched_event"));
    let ids: (Value, Value) = (
        waiting.field("message_id").await?,
        done.field("message_id").await?,
    );
    let mut is_same = ids.0 == ids.1;
    if is_same && !is_true(&ids.0) {
        let time = "timestamp";
        is_same = waiting.field::<Value>(time).await? == done.field::<Value>(time).await?;
    }
    if !is_same {
        forget(this, REPEATS, &key).await?;
        return Ok(0.0);
    }
    let repeats = this.part(REPEATS).await?;
    let count: i64 = repeats.call("get", (&key, 0)).await?;
    repeats.run("__setitem__", (&key, count + 1)).await?;
    if count == 0 {
        return Ok(0.0);
    }
    let first: Value = this.field("_REQUEUE_BACKOFF_INITIAL_SECONDS").await?;
    let most: Value = this.field("_REQUEUE_BACKOFF_MAX_SECONDS").await?;
    let delay = this.other("gateway.platforms.base:jittered_backoff");
    let limits = json!({"base_delay": first, "max_delay": most, "jitter_ratio": 0.0});
    let delay: f64 = delay.call_named("", [count], limits).await?;
    let (tag, session) = (tag(this).await?, shown(&key));
    let line = format!(
        "{tag} Handler re-queued a pending event for {session} again (session busy elsewhere); backing off {delay:.2}s"
    );
    if count == 1 {
        tracing::info!("{line}");
    } else {
        tracing::debug!("{line}");
    }
    Ok(delay)
}

/// Cancels all turns at the end of the gateway, and keeps the messages that wait in a file.
async fn end_all(this: &Live<'_>) -> Result<()> {
    let all = this.part(ALL_TASKS).await?;
    // A message can start a new turn while the others end.
    for _ in 0..5 {
        let mut tasks = Vec::new();
        for task in all.items().await? {
            if !task.says("done", ()).await? {
                tasks.push(task);
            }
        }
        if tasks.is_empty() {
            break;
        }
        let ended = this.part(ENDED).await?;
        let mut ends = Vec::new();
        for task in &tasks {
            ended.run("add", [task]).await?;
            task.run("cancel", ()).await?;
        }
        for task in &tasks {
            ends.extend(this.other("asyncio:shield").later("", [task]).await?);
        }
        let gather = this.other("asyncio:gather");
        let end = gather
            .later_named("", ends, json!({"return_exceptions": true}))
            .await?;
        let wait = this.other("asyncio:wait_for");
        match wait.run_named("", [end], json!({"timeout": 5.0})).await {
            Err(error) if error.is("builtins:TimeoutError") => {
                let mut count = 0;
                for task in &tasks {
                    count += usize::from(!task.says("done", ()).await?);
                }
                let tag = tag(this).await?;
                tracing::warn!(
                    "{tag} {count} background task(s) did not exit within 5s; releasing tracking and letting them \
                     unwind in the background"
                );
                break;
            }
            done => done?,
        }
    }
    let pending = this.part(PENDING).await?;
    let keep = this.other("gateway.shutdown_flush:flush_pending_to_file");
    let why = json!({"reason": "adapter_shutdown"});
    // The end of the gateway goes on without the file.
    drop(caught(keep.run_named("", [&pending], why).await)?);
    let states = this.part_of("_text_debounce_store", ()).await?;
    for state in states.part_of("values", ()).await?.items().await? {
        state.run("cancel_timer", ()).await?;
    }
    for list in [ALL_TASKS, ENDED, TASKS, PENDING, GUARDS, REPEATS] {
        this.part(list).await?.run("clear", ()).await?;
    }
    states.run("clear", ()).await
}
