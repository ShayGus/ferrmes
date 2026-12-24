//! The threads that run the turns of the HTTP interface, and how many of them work now. The stop of the gateway waits
//! for them before it closes the databases.

use std::time::Instant;

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, set_name},
    busy::{NONE, made},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Object,
    },
    turn::tools::{all_of, each_of, fields, given, made_with, tell},
};

macro_rules! runs {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_runs:", $name)
    };
}

const THREADS: &str = runs!("_API_TURN_EXECUTOR");
const THREADS_LOCK: &str = runs!("_API_TURN_EXECUTOR_LOCK");
const LIVE: &str = runs!("_API_WORKER_LIVE");
const LOCK: &str = runs!("_API_WORKER_LOCK");
const RELEASE: &str = runs!("_submit_api_worker.<locals>._release");
const COUNTED: &str = runs!("_submit_api_worker.<locals>._counted");
const UNLESS_RUN: &str = runs!("_ReleaseUnlessRun.submit.<locals>.<lambda>");

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(runs!("api_turn_executor"), |call| async {
        let threads = Live::name(call, THREADS);
        let find = async {
            if !threads.field::<Value>("").await?.is_null() {
                return Ok(());
            }
            let named = json!({"thread_name_prefix": "hermes-api-turn"});
            let new = made_with(runs!("_UnboundedThreadExecutor"), &NONE, named);
            set_name(&threads, THREADS, &new).await
        };
        threads.other(THREADS_LOCK).hold("", find).await?;
        Ok::<_, HermesError>(Object::name(THREADS))
    }),
    flow!(runs!("retire_api_turn_executor"), |call| async {
        let near = Live::name(call, THREADS_LOCK);
        let take = async {
            let old = near
                .other("builtins:tuple")
                .part_of("", [[Object::name(THREADS)]])
                .await?;
            set_name(&near, THREADS, &Value::Null).await?;
            old.item(0).await
        };
        let old = near.hold("", take).await?;
        if let Some(old) = &old {
            old.call_named::<()>("shutdown", (), json!({"wait": false}))
                .await?;
        }
        Ok::<_, HermesError>(old)
    }),
    flow!(runs!("api_worker_live_count"), |call| async {
        let lock = Live::name(call, LOCK);
        lock.hold("", lock.other(LIVE).field::<Value>("")).await
    }),
    flow!(
        runs!("wait_api_workers_idle"),
        |call, timeout: Option<f64>| async {
            let lock = Live::name(call, LOCK);
            lock.hold("", wait(&lock, timeout)).await
        }
    ),
    flow!(runs!("on_turn_executor"), |call| async {
        let near = Live::argument(call, "fn");
        let context = made("contextvars:copy_context", &NONE);
        let mut args = vec![made("builtins:getattr", &(context, "run")), given("fn")];
        args.extend(each_of(&near.given("args")).await?);
        let work = made_with(
            "functools:partial",
            &args,
            all_of(call, "kwargs").await?.into(),
        );
        let run = made("asyncio:get_running_loop", &NONE);
        let run = made("builtins:getattr", &(run, "run_in_executor"));
        let run = (run, made(runs!("api_turn_executor"), &NONE), work);
        let future = near.other("operator:call").later("", run).await?;
        near.made_by("asyncio:wait_for", (future, Value::Null))
            .await
    }),
    Rule::plain(runs!("_ReleaseUnlessRun.__init__"), &[], |_| {
        fields(&[
            ("_executor", given("executor")),
            ("_release", given("release")),
            ("_ran", given("ran")),
        ])
    }),
    flow!(runs!("_ReleaseUnlessRun.submit"), |call| async {
        let this = Live::argument(call, "self");
        let mut args = vec![given("fn")];
        args.extend(each_of(&this.given("args")).await?);
        let named = all_of(call, "kwargs").await?.into();
        let future = this.part_of_named("_executor.submit", args, named).await?;
        let end = this
            .callback(UNLESS_RUN, json!({"this": this}), &["_f"])
            .await?;
        tell(&future, "add_done_callback", [end]).await?;
        Ok::<_, HermesError>(future)
    }),
    inner!(UNLESS_RUN, |call| async {
        let this = Live::argument(call, "this");
        if this.call::<bool>("_ran", ()).await? {
            return Ok(());
        }
        tell(&this, "_release", ()).await
    }),
    flow!(runs!("_submit_api_worker"), |call| async {
        submit(&Live::argument(call, "loop")).await
    }),
    inner!(RELEASE, |call| async {
        release(&Live::argument(call, "ran")).await
    }),
    inner!(COUNTED, |call| async {
        let ran = Live::argument(call, "ran");
        tell(&ran, "append", [true]).await?;
        let done = ran.given("fn").make("", ()).await;
        release(&ran).await?;
        done
    }),
];

/// Waits until no turn is in its thread. The caller has the lock.
async fn wait(lock: &Live<'_>, seconds: Option<f64>) -> Done<bool> {
    let start = Instant::now();
    loop {
        if lock.other(LIVE).field::<i64>("").await? <= 0 {
            return Ok(true);
        }
        let left = seconds.map(|seconds| seconds - start.elapsed().as_secs_f64());
        if left.is_some_and(|left| left <= 0.0) {
            return Ok(false);
        }
        tell(lock, "wait", [left]).await?;
    }
}

async fn count(near: &Live<'_>, more: i64) -> Done<()> {
    let lock = near.other(LOCK);
    let work = async {
        let live: i64 = near.other(LIVE).field("").await?;
        set_name(near, LIVE, &(live + more).into()).await?;
        if more < 0 {
            tell(&lock, "notify_all", ()).await
        } else {
            Ok(())
        }
    };
    lock.hold("", work).await
}

/// Gives the place of a turn back.
async fn release(near: &Live<'_>) -> Done<()> {
    count(near, -1).await?;
    match near.given_or_none("drain_gate") {
        Some(gate) => tell(&gate, "release", ()).await,
        None => Ok(()),
    }
}

/// Gives a turn to a thread. The count goes up here, before the thread begins, and down at the end of the thread. When
/// the thread never begins, the count goes down here. A count that stays would keep the databases open for ever.
async fn submit<'a>(event_loop: &Live<'a>) -> Done<Option<Live<'a>>> {
    count(event_loop, 1).await?;
    let gate = event_loop.given_or_none("drain_gate");
    if let Some(gate) = &gate {
        tell(gate, "acquire", ()).await?;
    }
    let ran = event_loop.other("builtins:list").part_of("", ()).await?;
    let start = async {
        let known = json!({"ran": ran, "drain_gate": gate, "fn": given("fn")});
        let counted = event_loop.callback(COUNTED, known.clone(), &[]).await?;
        let release = event_loop.callback(RELEASE, known, &[]).await?;
        // A list with something in it is true, and the thread puts something into it first.
        let has_run = made("functools:partial", &(Object::name("builtins:bool"), &ran));
        let threads = made(runs!("api_turn_executor"), &NONE);
        let threads = made(runs!("_ReleaseUnlessRun"), &(threads, release, has_run));
        event_loop
            .later("run_in_executor", (threads, counted))
            .await
    };
    let started = start.await;
    if started.is_err() {
        release(&ran).await?;
    }
    started
}
