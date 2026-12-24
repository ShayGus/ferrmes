//! The threads for the turns. There is no limit, because each turn can wait for a person or for a model for a long time.
//! A thread without work waits for the next turn for a minute.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, things},
    busy::{NONE, made},
    commands::step::log_error,
    python::str_of,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

use super::tools::{each_of, fields, given, inside, named_of, new, set_all, tell};

macro_rules! pool {
    ($name:literal) => {
        concat!("gateway.turn_executor:", $name)
    };
}

macro_rules! threads {
    ($name:literal) => {
        concat!("gateway.turn_executor:_UnboundedThreadExecutor.", $name)
    };
}

const QUEUE: &str = "queue:SimpleQueue";
const LOCK: &str = "_lock";

pub(super) const RULES: &[Rule] = &[
    flow!(pool!("_on_event_loop"), |call| async {
        match Live::name(call, "asyncio:get_running_loop")
            .make("", ())
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if error.is("builtins:RuntimeError") => Ok(false),
            Err(error) => Err(error),
        }
    }),
    Rule::plain(pool!("_Worker.__init__"), &[], |_| {
        fields(&[
            ("thread", Value::Null),
            ("inbox", made(QUEUE, &NONE)),
            ("parked", false.into()),
        ])
    }),
    flow!(
        threads!("__init__"),
        |call, thread_name_prefix: String| async {
            let this = Live::argument(call, "self");
            let rows = [
                ("_prefix", given("thread_name_prefix")),
                ("_threads", made("builtins:set", &NONE)),
                ("_idle", json!([])),
                ("_shutdown", false.into()),
                (LOCK, made("threading:Lock", &NONE)),
                ("_n", 0.into()),
                ("_idle_timeout", given("idle_timeout")),
                ("_to_start", made(QUEUE, &NONE)),
                ("_cancel_queued", false.into()),
            ];
            set_all(&this, &rows).await?;
            let work = inside(&this, "_start_workers");
            let name = format!("{thread_name_prefix}_starter");
            let starter = json!({"target": work, "name": name, "daemon": true});
            let starter = this
                .other("threading:Thread")
                .part_of_named("", (), starter)
                .await?;
            this.set("_starter", &starter).await?;
            tell(&starter, "start", ()).await
        }
    ),
    flow!(threads!("submit"), |call| async {
        submit(&Live::argument(call, "self")).await
    }),
    flow!(threads!("_new_worker"), |call, start: bool| async {
        let this = Live::argument(call, "self"); // the caller has the lock
        let count = this.field::<i64>("_n").await? + 1;
        this.set("_n", count).await?;
        let worker = new(&this, pool!("_Worker")).await?;
        let prefix = str_of(&this.field("_prefix").await?);
        let args = Tuple {
            items: (&worker, given("item")),
        };
        let thread = json!({
            "target": inside(&this, "_work"), "args": args, "name": format!("{prefix}_{count}"), "daemon": true,
        });
        let thread = this
            .other("threading:Thread")
            .part_of_named("", (), thread)
            .await?;
        worker.set("thread", &thread).await?;
        if start {
            tell(&thread, "start", ()).await?;
        }
        Ok::<_, HermesError>(Tuple {
            items: (worker, thread),
        })
    }),
    flow!(threads!("_start_workers"), |call| async {
        let this = Live::argument(call, "self");
        while let Some(item) = this.make("_to_start.get", ()).await? {
            start_later(&this, &item).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(threads!("_work"), |call| async {
        let this = Live::argument(call, "self");
        let worker = this.given("worker");
        let mut item = this.given_or_none("item");
        while let Some(work) = item {
            run(&work).await?;
            item = this.make("_park", [&worker]).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(threads!("_park"), |call| async {
        park(
            &Live::argument(call, "self"),
            &Live::argument(call, "worker"),
        )
        .await
    }),
    flow!(threads!("shutdown"), |call, wait: bool| async {
        let this = Live::argument(call, "self");
        let close = async {
            let idle = things(&this, made("builtins:list", &[inside(&this, "_idle")])).await?;
            let rows = [
                ("_shutdown", true.into()),
                ("_cancel_queued", given("cancel_futures")),
                ("_idle", json!([])),
            ];
            set_all(&this, &rows).await?;
            Ok(idle)
        };
        let idle = this.hold(LOCK, close).await?;
        // The work that waits for a thread still runs, if the caller does not cancel it.
        tell(&this, "_to_start.put", [Value::Null]).await?;
        tell(&this, "_starter.join", ()).await?;
        let all = made("builtins:list", &[inside(&this, "_threads")]);
        let threads = this.hold(LOCK, things(&this, all)).await?;
        for worker in idle {
            tell(&worker, "inbox.put", [Value::Null]).await?;
        }
        if wait {
            for thread in threads {
                tell(&thread, "join", ()).await?;
            }
        }
        Ok::<_, HermesError>(())
    }),
];

async fn submit<'a>(this: &Live<'a>) -> Done<Live<'a>> {
    let future = new(this, "concurrent.futures:Future").await?;
    let item = json!(Tuple {
        items: (&future, given("fn"), given("args"), given("kwargs"))
    });
    let is_on_loop: bool = this.function(pool!("_on_event_loop"), ()).await?;
    let hand_over = async {
        if this.field("_shutdown").await? {
            let text = "cannot schedule new futures after shutdown";
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
        if this
            .function::<usize>("builtins:len", [inside(this, "_idle")])
            .await?
            > 0
        {
            let worker = this.part_of("_idle.pop", ()).await?; // the thread that worked last
            tell(this, "_threads.add", [inside(&worker, "thread")]).await?;
            return tell(&worker, "inbox.put", [&item]).await;
        }
        if is_on_loop {
            // The start of a thread can take a moment, and the event loop must not wait for it.
            return tell(this, "_to_start.put", [&item]).await;
        }
        let worker = this.part_of("_new_worker", [&item]).await?;
        tell(
            this,
            "_threads.add",
            [made("operator:getitem", &(worker, 1))],
        )
        .await
    };
    this.hold(LOCK, hand_over).await?;
    Ok(future)
}

/// Starts a thread for work that came from the event loop.
async fn start_later(this: &Live<'_>, item: &Live<'_>) -> Done<()> {
    let future = item.part_of("__getitem__", [0]).await?;
    let make = async {
        if this.field("_cancel_queued").await? {
            future.call::<bool>("cancel", ()).await?;
        }
        if future.call("cancelled", ()).await? {
            return Ok(None);
        }
        this.make_named("_new_worker", [item], json!({"start": false}))
            .await
    };
    let Some(new) = this.hold(LOCK, make).await? else {
        return Ok(());
    };
    let (worker, thread) = (
        new.part_of("__getitem__", [0]).await?,
        new.part_of("__getitem__", [1]).await?,
    );
    match tell(&thread, "start", ()).await {
        Err(error) if error.is("builtins:RuntimeError") => {
            // The computer has no more threads. The caller gets the error.
            match tell(&future, "set_exception", [error]).await {
                Err(late) if late.class_name() == "InvalidStateError" => return Ok(()), // nobody waits any more
                done => return done,
            }
        }
        done => done?,
    }
    let keep = async {
        let is_parked = worker.field("parked").await?;
        if is_parked {
            Ok(())
        } else {
            tell(this, "_threads.add", [&thread]).await
        }
    };
    this.hold(LOCK, keep).await
}

/// Does the work, and gives its result or its error to the caller. It gets no settings of the work before.
async fn run(item: &Live<'_>) -> Done<()> {
    let future = item.part_of("__getitem__", [0]).await?;
    if !future
        .call::<bool>("set_running_or_notify_cancel", ())
        .await?
    {
        return Ok(());
    }
    let mut args = vec![made("operator:getitem", &(item, 1))];
    args.extend(each_of(&item.part_of("__getitem__", [2]).await?).await?);
    let named = named_of(&item.part_of("__getitem__", [3]).await?).await?;
    let empty = new(item, "contextvars:Context").await?;
    match empty.make_named("run", args, named.into()).await {
        Ok(result) => tell(&future, "set_result", [result]).await,
        Err(error) => tell(&future, "set_exception", [error]).await,
    }
}

/// Waits for the next work. `None` ends the thread.
async fn park<'a>(this: &Live<'a>, worker: &Live<'a>) -> Done<Option<Live<'a>>> {
    let reset = "gateway.turn_thread_reset:reset_reused_thread_state";
    let reset = except(this.function::<()>(reset, ()).await)?;
    if let Err(error) = &reset {
        let text = "turn worker state reset failed; retiring the thread";
        log_error(this, "gateway.turn_executor", "warning", text, error).await?;
    }
    let wait = async {
        worker.set("parked", true).await?;
        tell(this, "_threads.discard", [inside(worker, "thread")]).await?;
        if this.field("_shutdown").await? || reset.is_err() {
            return Ok(false);
        }
        tell(this, "_idle.append", [worker]).await?;
        Ok(true)
    };
    if !this.hold(LOCK, wait).await? {
        return Ok(None);
    }
    let limit = json!({"timeout": inside(this, "_idle_timeout")});
    match worker.make_named("inbox.get", (), limit).await {
        Err(error) if error.class_name() == "Empty" => {}
        item => return item,
    }
    let leave = async {
        let is_idle = this.call("_idle.__contains__", [worker]).await?;
        if is_idle {
            tell(this, "_idle.remove", [worker]).await?;
        }
        Ok(is_idle)
    };
    if this.hold(LOCK, leave).await? {
        return Ok(None);
    }
    // New work took this thread at the last moment. It comes now.
    worker.make("inbox.get", ()).await
}
