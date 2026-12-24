//! The count of the work that threads do for the HTTP interface. A stop of the interface closes its databases only when
//! no thread works any more, also when the request behind the work is gone.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    access::ask::{Done, except, must},
    busy::{NONE, made},
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Truth, Tuple, is_true},
    },
    turn::tools::{all_of, attributes, each_of, fields, given, inside, made_with, quiet, tell},
};

macro_rules! drain {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_drain:", $name)
    };
}

/// All work of this program.
const ALL: &str = drain!("_GLOBAL_GATE");
const COUNTED: &str = drain!("_run_counted.<locals>._counted");
const SETTLED: &str = drain!("_run_counted.<locals>._settled");
const IN_THREAD: &str =
    drain!("_DrainedAwaitableRepository.__getattr__.<locals>._counted_executor_verb");
const IN_LOOP: &str =
    drain!("_DrainedAwaitableRepository.__getattr__.<locals>._counted_async_verb");

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(drain!("DrainGate.__init__"), &[], |_| {
        fields(&[
            ("_lock", made("threading:Condition", &NONE)),
            ("_live", 0.into()),
            ("_teardown_lock", made("threading:Lock", &NONE)),
            ("_teardown_events", Value::Null),
        ])
    }),
    flow!(drain!("DrainGate.acquire"), |call| async {
        count(&Live::argument(call, "self"), 1).await
    }),
    flow!(drain!("DrainGate.release"), |call| async {
        count(&Live::argument(call, "self"), -1).await
    }),
    flow!(drain!("DrainGate.live_count"), |call| async {
        let gate = Live::argument(call, "self");
        gate.hold("_lock", gate.field::<Value>("_live")).await
    }),
    flow!(
        drain!("DrainGate.wait_idle"),
        |call, timeout: Option<f64>| async {
            let gate = Live::argument(call, "self");
            gate.hold("_lock", wait(&gate, timeout)).await
        }
    ),
    flow!(drain!("DrainGate.to_thread"), |call| async {
        run(call, &Live::argument(call, "self"), Value::Null).await
    }),
    flow!(drain!("DrainGate.run_in_executor"), |call| async {
        run(call, &Live::argument(call, "self"), given("executor")).await
    }),
    flow!(drain!("drain_gate"), |call| async {
        gate_of(&Live::argument(call, "adapter")).await
    }),
    flow!(drain!("live_count"), |call| async {
        Live::name(call, ALL).call::<Value>("live_count", ()).await
    }),
    flow!(drain!("_run_counted"), |call| async {
        run_counted(call).await
    }),
    inner!(COUNTED, |call| async {
        let state = Live::argument(call, "state");
        let start = async {
            let is_late: bool = state.call("get", ["abandoned"]).await?;
            state.put("", "ran", true).await.map(|()| is_late)
        };
        // The request ended before the work began. Its end gave the place back already.
        if state.given("lock").hold("", start).await? {
            return Ok(None);
        }
        let done = state.given("work").make("", ()).await;
        release(&state).await?;
        done
    }),
    inner!(SETTLED, |call| async {
        settle(&Live::argument(call, "state")).await
    }),
    flow!(drain!("to_thread"), |call| async {
        let args = each_of(&Live::argument(call, "args")).await?;
        let args: Vec<_> = [given("fn")].into_iter().chain(args).collect();
        let named = all_of(call, "kwargs").await?.into();
        Live::name(call, ALL)
            .make_named("to_thread", args, named)
            .await
    }),
    flow!(drain!("wait_idle"), |call, timeout: Option<f64>| async {
        wait_for_all(call, timeout).await
    }),
    flow!(drain!("_complete_verb"), |call| async {
        let near = Live::argument(call, "verb");
        let args = each_of(&near.given("args")).await?;
        let named = all_of(call, "kwargs").await?.into();
        let result = near.later_named("", args, named).await?;
        if let Some(result) = &result
            && near.function("inspect:isgenerator", [result]).await?
        {
            return near.made_by("builtins:tuple", [result]).await;
        }
        Ok(result)
    }),
    Rule::plain(drain!("_DrainedAwaitableRepository.__init__"), &[], |_| {
        fields(&[("_repo", given("repo")), ("_gate", given("gate"))])
    }),
    flow!(
        drain!("_DrainedAwaitableRepository.__getattr__"),
        |call, name: String| async { repository_verb(&Live::argument(call, "self"), &name).await }
    ),
    flow!(IN_THREAD, |call| async {
        let gate = Live::argument(call, "gate");
        let end = Object::name(drain!("_complete_verb"));
        let work = (
            given("executor"),
            end,
            given("verb"),
            given("args"),
            given("kwargs"),
        );
        gate.make("run_in_executor", work).await
    }),
    flow!(IN_LOOP, |call| async {
        let verb = Live::argument(call, "verb");
        let work = verb.make_named(
            "",
            each_of(&verb.given("args")).await?,
            all_of(call, "kwargs").await?.into(),
        );
        while_counted(&verb.given("gate"), work).await
    }),
    Rule::plain(drain!("_DrainedAwaitableStore.__init__"), &[], |_| {
        fields(&[("_aio", given("aio")), ("_gate", given("gate"))])
    }),
    flow!(drain!("_DrainedAwaitableStore.call"), |call| async {
        let this = Live::argument(call, "self");
        let (aio, gate) = (this.part("_aio").await?, this.part("_gate").await?);
        if aio
            .is_one_of(&["persistence.core.aio:AwaitableStore"])
            .await?
        {
            let end = Object::name(drain!("_complete_verb"));
            let executor = inside(&aio, "_store.executor");
            let work = (executor, end, given("fn"), given("args"), given("kwargs"));
            return gate.make("run_in_executor", work).await;
        }
        let args = each_of(&this.given("args")).await?;
        let args: Vec<_> = [given("fn")].into_iter().chain(args).collect();
        let named = all_of(call, "kwargs").await?.into();
        while_counted(&gate, aio.make_named("call", args, named)).await
    }),
    flow!(
        drain!("_DrainedAwaitableStore.__getattr__"),
        |call, name: String| async {
            let near = Live::argument(call, "name");
            let real = made("builtins:getattr", &(given("self._aio"), &name));
            if name.starts_with('_') {
                return near
                    .other("builtins:getattr")
                    .later("", (given("self._aio"), &name))
                    .await;
            }
            let args = (real, given("self._gate"));
            near.made_by(drain!("_DrainedAwaitableRepository"), args)
                .await
        }
    ),
    Rule::plain(drain!("_DrainedStore.__init__"), &[], |_| {
        fields(&[("_store", given("store")), ("_gate", given("gate"))])
    }),
    Rule::plain(drain!("_DrainedStore.aio"), &[], |_| {
        let args = (given("self._store.aio"), given("self._gate"));
        Some(made(drain!("_DrainedAwaitableStore"), &args).into())
    }),
    Rule::plain(drain!("_DrainedStore.__getattr__"), &[], |call| {
        let name: String = call.get("name")?;
        Some(made("builtins:getattr", &(given("self._store"), name)).into())
    }),
    flow!(drain!("wrap_store_aio"), |call| async {
        let store = Live::argument(call, "store");
        if store.is_one_of(&[drain!("_DrainedStore")]).await?
            && store
                .part("_gate")
                .await?
                .same(&store.given("gate"))
                .await?
        {
            return Ok(Some(store));
        }
        store
            .made_by(drain!("_DrainedStore"), (&store, given("gate")))
            .await
    }),
    flow!(drain!("close_owned_stores"), |call| async {
        close_stores(&Live::argument(call, "adapter")).await
    }),
    flow!(drain!("_run_teardown"), |call| async {
        let adapter = Live::argument(call, "adapter");
        let done = tear_down(&adapter).await;
        tell(&adapter.given("memory_done"), "set", ()).await?;
        tell(&adapter.given("stores_done"), "set", ()).await?;
        done
    }),
    flow!(drain!("_start_teardown"), |call| async {
        start_end(&Live::argument(call, "gate")).await
    }),
    flow!(drain!("close_stores_after_drain"), |call| async {
        close_after_work(&Live::argument(call, "adapter")).await
    }),
];

/// Adds to the count. One less wakes up everybody who waits for the end of the work.
async fn count(gate: &Live<'_>, more: i64) -> Done<()> {
    let work = async {
        let live: i64 = gate.field("_live").await?;
        gate.set("_live", live + more).await?;
        if more < 0 {
            tell(gate, "_lock.notify_all", ()).await
        } else {
            Ok(())
        }
    };
    gate.hold("_lock", work).await
}

/// Waits until nothing works. The caller has the lock. The answer is `false` when the time is over before.
async fn wait(gate: &Live<'_>, seconds: Option<f64>) -> Done<bool> {
    let start = Instant::now();
    loop {
        if gate.field::<i64>("_live").await? <= 0 {
            return Ok(true);
        }
        let left = seconds.map(|seconds| seconds - start.elapsed().as_secs_f64());
        if left.is_some_and(|left| left <= 0.0) {
            return Ok(false);
        }
        tell(gate, "_lock.wait", [left]).await?;
    }
}

/// Runs a function in a thread that this gate counts.
async fn run<'a>(call: &'a Call, gate: &Live<'a>, executor: Value) -> Done<Option<Live<'a>>> {
    let args = each_of(&gate.given("args")).await?;
    let args: Vec<_> = [json!(gate), executor, given("fn")]
        .into_iter()
        .chain(args)
        .collect();
    let named = all_of(call, "kwargs").await?.into();
    gate.other(drain!("_run_counted"))
        .make_named("", args, named)
        .await
}

/// The adapters of some tests get their gate only here, and only one thread may make it.
static ONE_GATE: Mutex<()> = Mutex::const_new(());

async fn gate_of<'a>(adapter: &Live<'a>) -> Done<Live<'a>> {
    let known = async || {
        let class = [drain!("DrainGate")];
        match adapter.child("_drain_gate").await? {
            Some(gate) if gate.is_one_of(&class).await? => Ok(Some(gate)),
            _ => Ok::<_, HermesError>(None),
        }
    };
    if let Some(gate) = known().await? {
        return Ok(gate);
    }
    let _guard = ONE_GATE.lock().await;
    if let Some(gate) = known().await? {
        return Ok(gate);
    }
    let gate = adapter.other(drain!("DrainGate")).part_of("", ()).await?;
    adapter.set("_drain_gate", &gate).await?;
    Ok(gate)
}

/// Runs a function in a thread. The count goes down when the function returns, or when the thread never began.
async fn run_counted(call: &Call) -> Done<Option<Live<'_>>> {
    let gate = Live::argument(call, "gate");
    let all = gate.other(ALL);
    let gates = if gate.same(&all).await? {
        vec![&gate]
    } else {
        vec![&gate, &all]
    };
    let context = made("contextvars:copy_context", &NONE);
    let args = each_of(&gate.given("args")).await?;
    let args: Vec<_> = [made("builtins:getattr", &(context, "run")), given("fn")]
        .into_iter()
        .chain(args)
        .collect();
    let work = made_with(
        "functools:partial",
        &args,
        all_of(call, "kwargs").await?.into(),
    );
    let state = json!({"ran": false, "abandoned": false, "gates": gates});
    let state = gate.other("builtins:dict").part_of("", [state]).await?;
    let known = json!({"state": state, "lock": made("threading:Lock", &NONE), "work": work});
    let known = gate.other("builtins:dict").part_of("", [known]).await?;
    let part = |name: &str| made("operator:getitem", &(&known, name));
    let settled = json!({"state": state, "lock": part("lock")});
    let settled = gate.callback(SETTLED, settled, &["_future"]).await?;
    let known = json!({"state": state, "lock": part("lock"), "work": part("work")});
    let counted = gate.callback(COUNTED, known, &[]).await?;
    for gate in gates {
        tell(gate, "acquire", ()).await?;
    }
    let event_loop = made("asyncio:get_running_loop", &NONE);
    let run = made("builtins:getattr", &(event_loop, "run_in_executor"));
    let future = gate
        .other("operator:call")
        .later("", (run, given("executor"), counted))
        .await;
    let future = match future {
        Err(error) => {
            state.put("", "abandoned", true).await?;
            release(&state).await?;
            return Err(error);
        }
        future => must(future?)?,
    };
    tell(&future, "add_done_callback", [settled]).await?;
    gate.made_by("asyncio:wait_for", (future, Value::Null))
        .await
}

/// Gives the place of the work back on each gate.
async fn release(state: &Live<'_>) -> Done<()> {
    let gates = state.part_of("__getitem__", ["gates"]).await?;
    for place in 0..gates.length().await? {
        tell(&must(gates.item(place).await?)?, "release", ()).await?;
    }
    Ok(())
}

/// The end of the task. If the work never began, nobody else gives its place back.
async fn settle(state: &Live<'_>) -> Done<()> {
    let is_mine = async {
        let is_done = |key: &'static str| state.call::<bool>("get", [key]);
        if is_done("ran").await? || is_done("abandoned").await? {
            return Ok(false);
        }
        state.put("", "abandoned", true).await.map(|()| true)
    };
    if state.given("lock").hold("", is_mine).await? {
        release(state).await?;
    }
    Ok(())
}

/// Waits for the work of one gate, or for all work and all turns of this program.
async fn wait_for_all(call: &Call, seconds: Option<f64>) -> Done<bool> {
    if let Some(gate) = Live::optional(call, "gate") {
        return gate.call("wait_idle", [seconds]).await;
    }
    let end = seconds
        .map(|seconds| Instant::now() + Duration::try_from_secs_f64(seconds).unwrap_or_default());
    let left = || end.map(|end| end.saturating_duration_since(Instant::now()).as_secs_f64());
    let all = Live::name(call, ALL);
    let turns = all.other("gateway.platforms.api_server_runs:wait_api_workers_idle");
    loop {
        if !all.call::<bool>("wait_idle", [left()]).await?
            || !turns.call::<Truth>("", [left()]).await?.0
        {
            return Ok(false);
        }
        if all.call::<i64>("live_count", ()).await? <= 0 {
            return Ok(true);
        }
    }
}

/// A function of a database for the event loop. The gate counts each call of it.
async fn repository_verb<'a>(this: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    let repository = this.part("_repo").await?;
    let read = this.other("builtins:getattr");
    let real = read.later("", (&repository, name)).await?;
    let Some(verb) = &real else {
        return Ok(real);
    };
    if name.starts_with('_') || !this.function::<bool>("builtins:callable", [verb]).await? {
        return Ok(real);
    }
    let mut known = json!({"gate": this.part("_gate").await?, "verb": verb});
    let mut to = IN_LOOP;
    let mut original = json!(verb);
    if repository
        .is_one_of(&["persistence.core.aio:AwaitableRepository"])
        .await?
    {
        original = json!(
            read.part_of("", (inside(&repository, "_repository"), name))
                .await?
        );
        known["verb"] = original.clone();
        known["executor"] = inside(&repository, "_executor");
        to = IN_THREAD;
    }
    let counted = this.callback(to, known, &["*args", "**kwargs"]).await?;
    this.made_by("functools:update_wrapper", (counted, original))
        .await
}

async fn while_counted<T>(gate: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    tell(gate, "acquire", ()).await?;
    let done = work.await;
    tell(gate, "release", ()).await?;
    done
}

/// Closes all databases that the adapter opened.
async fn close_stores(adapter: &Live<'_>) -> Done<()> {
    let nothing = made("builtins:dict", &NONE);
    let find = adapter.other("builtins:getattr");
    let routed = find
        .part_of("", (adapter, "_response_stores", nothing))
        .await?;
    let mut stores = Vec::from_iter(adapter.child("_response_store").await?);
    let more = made("operator:call", &[inside(&routed, "values")]);
    stores.extend(crate::access::ask::things(adapter, more).await?);
    tell(&routed, "clear", ()).await?;
    for store in stores {
        // A thread that still writes has the lock of the database, so this can wait.
        if let Err(error) = except(tell(&store, "close", ()).await)? {
            let [name] = attributes(adapter, ["name"]).await?;
            let name = if name.is_null() {
                "api_server".into()
            } else {
                str_of(&name)
            };
            tracing::debug!("Failed to close response store for {name}: {error}");
        }
    }
    let close = "gateway.platforms.api_server_runs:_close_run_idempotency_store";
    adapter.function::<()>(close, [adapter]).await?;
    if let Some(close) = adapter.child("_close_cached_session_dbs").await?
        && adapter.function("builtins:callable", [&close]).await?
    {
        tell(&close, "", ()).await?;
    }
    Ok(())
}

/// The end of the interface: first the memories of the chats, then the threads, then the databases.
async fn tear_down(adapter: &Live<'_>) -> Done<()> {
    if let Some(memories) = adapter.child("_memory_sessions").await? {
        quiet(tell(&memories, "close_all", ()).await)?;
    }
    tell(&adapter.given("memory_done"), "set", ()).await?;
    tell(&adapter.given("gate"), "wait_idle", ()).await?;
    adapter
        .function::<()>(drain!("close_owned_stores"), [adapter])
        .await
}

/// Starts the thread that ends the interface, once. A cancel of the request to stop does not reach this thread.
async fn start_end<'a>(gate: &Live<'a>) -> Done<Option<Live<'a>>> {
    let event = gate.other("threading:Event");
    let begin = async {
        if let Some(events) = gate.child("_teardown_events").await? {
            return Ok((events, true));
        }
        let events = [event.part_of("", ()).await?, event.part_of("", ()).await?];
        gate.set("_teardown_events", Tuple { items: events })
            .await?;
        Ok((gate.part("_teardown_events").await?, false))
    };
    let (events, is_running) = gate.hold("_teardown_lock", begin).await?;
    if is_running {
        return Ok(Some(events));
    }
    let done = [events.item(0).await?, events.item(1).await?];
    let run = Object::name(drain!("_run_teardown"));
    let args = Tuple {
        items: (given("adapter"), gate, &done[0], &done[1]),
    };
    let named = json!({"args": args, "name": "api-server-store-close"});
    let thread = gate.other("agent.memory_provider:spawn_context_thread");
    let start = async {
        let thread = thread.part_of_named("", [run], named).await?;
        tell(&thread, "start", ()).await
    };
    if let Err(error) = start.await {
        gate.hold("_teardown_lock", gate.set("_teardown_events", Value::Null))
            .await?;
        for event in done.iter().flatten() {
            tell(event, "set", ()).await?;
        }
        return Err(error);
    }
    Ok(Some(events))
}

/// The last step of the stop of the interface. When it takes too long, the thread goes on in the background.
async fn close_after_work(adapter: &Live<'_>) -> Done<()> {
    let gate = adapter
        .other(drain!("drain_gate"))
        .part_of("", [adapter])
        .await?;
    let events = adapter
        .other(drain!("_start_teardown"))
        .part_of("", (adapter, &gate))
        .await?;
    let [memories, stores] = [events.item(0).await?, events.item(1).await?];
    let (memories, stores) = (must(memories)?, must(stores)?);
    let thread = adapter.other("asyncio:to_thread");
    let work = async {
        thread.call::<()>("", [inside(&memories, "wait")]).await?;
        let longest = Object::name(drain!("STORE_CLOSE_WAIT_S"));
        let is_idle: Value = thread
            .call("", (inside(&gate, "wait_idle"), longest))
            .await?;
        if is_true(&is_idle) {
            thread.call::<()>("", [inside(&stores, "wait")]).await?;
        }
        Ok(())
    };
    let done = work.await;
    if !stores.call::<bool>("is_set", ()).await? {
        let [name] = attributes(adapter, ["name"]).await?;
        let name = if name.is_null() {
            "api_server".into()
        } else {
            str_of(&name)
        };
        tracing::info!("[{name}] API server stores close once in-flight work finishes");
    }
    done
}
