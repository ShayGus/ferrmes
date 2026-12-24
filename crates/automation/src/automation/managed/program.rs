//! The program of one turn, as the gateway holds it. One thread writes the orders into it, one thread reads what it
//! says, and the turn waits for one message at a time. A stop has one time limit, from the first stop on.

use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::refusal,
    busy::{NONE, made},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, PlainRef, Tuple},
    },
    turn::tools::{fields, give, give_with, given, inside, made_with, set_all, tell},
};

macro_rules! worker {
    ($name:literal) => {
        concat!("gateway.session_managed_worker:ManagedWorker.", $name)
    };
}

const CLOCK: &str = "gateway.session_managed_worker:time.monotonic";
const THREAD: &str = "agent.memory_provider:spawn_context_thread";
const BAD: &str = "invalid_managed_worker_bootstrap";
const LATE: &str = "subprocess:TimeoutExpired";

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_managed_worker:worker_turn_scope", |call| {
        turn_scope(call)
    }),
    flow!(worker!("__init__"), |call| async {
        let this = Live::argument(call, "self");
        let rows = [
            ("process", given("process")),
            ("worker", Value::Null),
            ("write_lock", made("threading:Lock", &NONE)),
            (
                "commands",
                made_with("queue:Queue", &NONE, json!({"maxsize": 16})),
            ),
            ("closed", made("threading:Event", &NONE)),
            ("last_frame_at", made(CLOCK, &NONE)),
            ("stop", made("asyncio:Event", &NONE)),
            ("stopped_at", Value::Null),
            ("stop_cause", Value::Null),
            ("reader", Value::Null),
            ("_demand", made("threading:Semaphore", &[0])),
            ("_requested", false.into()),
            ("_frames", made("collections:deque", &NONE)),
            ("_arrived", Value::Null),
            ("stderr_drain", Value::Null),
            ("secrets", json!([])),
            ("detachable", false.into()),
            ("handed_off", false.into()),
        ];
        set_all(&this, &rows).await?;
        let work = inside(&this, "_write_controls");
        let writer = json!({"target": work, "name": "managed-control-writer", "daemon": true});
        this.set("writer", made_with("threading:Thread", &NONE, writer))
            .await
    }),
    flow!(worker!("_write_controls"), |call| async {
        let this = Live::argument(call, "self");
        match write_orders(&this).await {
            Err(error)
                if is_a(&this, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                tell(&this, "closed.set", ()).await
            }
            done => done,
        }
    }),
    flow!(worker!("_read_frames"), |call| async {
        let this = Live::argument(call, "self");
        let done = read_frames(&this, &this.given("loop")).await;
        // No other thread closes the pipe while this one reads it.
        tell(&this, "process.stdout.close", ()).await?;
        done
    }),
    flow!(worker!("_read_turn_frame"), |call| async {
        let this = Live::argument(call, "self");
        let read = this.other("gateway.session_managed_worker:read_frame");
        let is_active = Object::name("gateway.session_managed_worker:ACTIVITY_FRAME");
        let ends = [
            "builtins:EOFError",
            "builtins:ValueError",
            "builtins:OSError",
            "builtins:RecursionError",
        ];
        loop {
            let item = match read.part_of("", [inside(&this, "process.stdout")]).await {
                Err(error) if is_a(&this, &error, &ends).await? => return Ok(json!(error)),
                item => item?,
            };
            if !this
                .function::<bool>("operator:eq", (&item, &is_active))
                .await?
            {
                return Ok(json!(item));
            }
            // The agent of the program still works. The turn does not see this message.
            this.set("last_frame_at", made(CLOCK, &NONE)).await?;
        }
    }),
    flow!(worker!("_deliver"), |call| async {
        let this = Live::argument(call, "self");
        this.set("last_frame_at", made(CLOCK, &NONE)).await?;
        tell(&this, "_frames.append", [given("item")]).await?;
        tell(&this, "_arrived.set", ()).await
    }),
    flow!(worker!("_take"), |call| async {
        let this = Live::argument(call, "self");
        let item = this.part_of("_frames.__getitem__", [0]).await?;
        if item.is_one_of(&["builtins:Exception"]).await? {
            // It stays there: each later read fails in the same way.
            return Err(this.call("_frames.__getitem__", [0]).await?);
        }
        this.make("_frames.popleft", ()).await?;
        this.set("_requested", false).await?;
        if this.call::<usize>("_frames.__len__", ()).await? == 0 {
            tell(&this, "_arrived.clear", ()).await?;
        }
        Ok(item)
    }),
    flow!(worker!("drain_stderr"), |call| async {
        let this = Live::argument(call, "self");
        // The secrets that the program has got until the line comes.
        let secrets = (Object::name("builtins:getattr"), &this, "secrets");
        let secrets = made("functools:partial", &secrets);
        let items = (
            inside(&this, "process.stderr"),
            given("path"),
            inside(&this, "process.pid"),
            secrets,
        );
        let named = json!({"name": "managed-stderr-drain", "args": Tuple { items }});
        let work = [Object::name(
            "gateway.session_managed_worker_log:drain_worker_stderr",
        )];
        let thread = this.other(THREAD).part_of_named("", work, named).await?;
        this.set("stderr_drain", &thread).await?;
        tell(&thread, "start", ()).await
    }),
    flow!(worker!("control"), |call, frame: Value| async {
        let this = Live::argument(call, "self");
        if this.call("closed.is_set", ()).await? {
            return Err(refusal("managed_worker_lost"));
        }
        if frame == json!({"type": "stop"}) {
            if this.child("stopped_at").await?.is_none() {
                this.set("stopped_at", made(CLOCK, &NONE)).await?;
            }
            tell(&this, "stop.set", ()).await?;
        }
        match tell(&this, "commands.put_nowait", [given("frame")]).await {
            Err(error) if error.class_name() == "Full" => {
                Err(refusal("worker_control_backpressure").because(&error))
            }
            done => done,
        }
    }),
    flow!(worker!("_stop_budget"), |call, ack: f64| async {
        time_to_stop(&Live::argument(call, "self"), ack).await
    }),
    flow!(worker!("next_frame"), |call, ack: f64| async {
        next_frame(&Live::argument(call, "self"), ack).await
    }),
    flow!(worker!("interrupt"), |call| async {
        order(&Live::argument(call, "self"), json!({"type": "stop"})).await
    }),
    flow!(worker!("respond"), |call| async {
        let [kind, id, value] = ["kind", "prompt_id", "value"].map(given);
        let answer = json!({"type": kind, "prompt_id": id, "value": value});
        order(&Live::argument(call, "self"), answer).await
    }),
    flow!(worker!("send"), |call| async {
        let this = Live::argument(call, "self");
        let write = async {
            let text = made(
                "gateway.session_managed_worker:encode_frame",
                &[given("frame")],
            );
            this.make("process.stdin.write", [text]).await?;
            tell(&this, "process.stdin.flush", ()).await?;
            if this.field("handed_off").await? {
                // `hand_off` came while this write was not ready, and left the end to it.
                tell(&this, "_hang_up", ()).await?;
            }
            Ok(())
        };
        this.hold("write_lock", write).await
    }),
    flow!(worker!("_signal_worker"), |call, kill: bool| async {
        let this = Live::argument(call, "self");
        match signal_worker(&this, kill).await {
            Err(error) if is_a(&this, &error, &["psutil:Error"]).await? => Ok(()),
            done => done,
        }
    }),
    flow!(worker!("_signal_group"), |call, kill: bool| async {
        signal_group(&Live::argument(call, "self"), kill).await
    }),
    flow!(worker!("hand_off"), |call| async {
        let this = Live::argument(call, "self");
        this.set("handed_off", true).await?;
        end_orders(&this).await
    }),
    flow!(worker!("_hang_up"), |call| async {
        let this = Live::argument(call, "self");
        let close = match this.child("process.hangup").await? {
            Some(close) => close,
            None => this.part("process.stdin.close").await?,
        };
        match close.make("", ()).await {
            Err(error)
                if is_a(&this, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                Ok(())
            }
            done => done.map(drop),
        }
    }),
    flow!(worker!("release"), |call| async {
        let this = Live::argument(call, "self");
        tell(&this, "closed.set", ()).await?;
        tell(&this, "_demand.release", ()).await?;
        join_writer(&this).await?;
        end_orders(&this).await?;
        join_reader(&this).await?;
        join(&this, "stderr_drain").await.map(drop)
    }),
    flow!(worker!("close"), |call| async {
        close(&Live::argument(call, "self")).await
    }),
    Rule::plain(
        "gateway.session_managed_worker:_HoldWrite.__init__",
        &[],
        |_| fields(&[("done", given("done")), ("stopped", false.into())]),
    ),
];

/// Writes the orders until the program ends. The caller of an order does not wait for the pipe.
async fn write_orders(this: &Live<'_>) -> Done<()> {
    while !this.call::<bool>("closed.is_set", ()).await? {
        let wait = json!({"timeout": 0.5});
        match this.make_named("commands.get", (), wait).await {
            Err(error) if error.class_name() == "Empty" => {}
            frame => tell(this, "send", [frame?]).await?,
        }
    }
    Ok(())
}

/// Reads one message each time that the turn asks for one, so the pipe never fills the memory.
async fn read_frames(this: &Live<'_>, turn: &Live<'_>) -> Done<()> {
    while this.call("_demand.acquire", ()).await? && !this.call::<bool>("closed.is_set", ()).await?
    {
        let item = this.part_of("_read_turn_frame", ()).await?;
        let give = (inside(this, "_deliver"), &item);
        match turn.make("call_soon_threadsafe", give).await {
            Err(error) if error.is("builtins:RuntimeError") => break, // the gateway has ended
            given => given.map(drop)?,
        }
        if item.is_one_of(&["builtins:Exception"]).await? {
            break;
        }
    }
    Ok(())
}

/// The seconds that are left of the time to stop. The time starts with the first stop.
async fn time_to_stop(this: &Live<'_>, limit: f64) -> Done<f64> {
    let start: f64 = this.field("stopped_at").await?;
    Ok(start + limit - this.function::<f64>(CLOCK, ()).await?)
}

async fn next_frame<'a>(this: &Live<'a>, limit: f64) -> Done<Live<'a>> {
    if this.child("reader").await?.is_none() {
        this.set("_arrived", made("asyncio:Event", &NONE)).await?;
        let items = (made("asyncio:get_running_loop", &NONE),);
        let named = json!({"name": "managed-frame-reader", "args": Tuple { items }});
        let work = [inside(this, "_read_frames")];
        let reader = this.other(THREAD).part_of_named("", work, named).await?;
        this.set("reader", &reader).await?;
        tell(&reader, "start", ()).await?;
    }
    if !has_frame(this).await? && !this.field::<bool>("_requested").await? {
        this.set("_requested", true).await?;
        tell(this, "_demand.release", ()).await?;
    }
    let arrived = start(this, "_arrived.wait").await?;
    let stopper = start(this, "stop.wait").await?;
    let found = frame_or_stop(this, &arrived, &stopper, limit).await;
    for wait in [stopper, arrived] {
        wait.make("cancel", ()).await?;
    }
    found
}

async fn has_frame(this: &Live<'_>) -> Done<bool> {
    Ok(this.call::<usize>("_frames.__len__", ()).await? > 0)
}

/// `asyncio.ensure_future(object.method())`.
async fn start<'a>(this: &Live<'a>, method: &str) -> Done<Live<'a>> {
    let work = this.later(method, ()).await?;
    let task = this
        .other("asyncio:ensure_future")
        .later("", [work])
        .await?;
    crate::access::ask::must(task)
}

async fn frame_or_stop<'a>(
    this: &Live<'a>,
    arrived: &Live<'a>,
    stopper: &Live<'a>,
    limit: f64,
) -> Done<Live<'a>> {
    let wait = this.other("asyncio:wait");
    if !has_frame(this).await? && !this.call::<bool>("stop.is_set", ()).await? {
        let first = json!({"timeout": given("timeout"), "return_when": "FIRST_COMPLETED"});
        let both = made("builtins:set", &[[arrived, stopper]]);
        wait.make_named("", [both], first).await?;
        if !has_frame(this).await? && !this.call::<bool>("stop.is_set", ()).await? {
            return Err(refusal("managed_worker_hello_timeout"));
        }
    }
    if !has_frame(this).await? {
        let left: f64 = this.call("_stop_budget", [limit]).await?;
        if left > 0.0 {
            let one = made("builtins:set", &[[arrived]]);
            wait.make_named("", [one], json!({"timeout": left})).await?;
        }
    }
    if !has_frame(this).await? {
        return Err(refusal("managed_worker_stopped"));
    }
    this.part_of("_take", ()).await
}

/// The next gateway gives the orders to a program that has it already.
async fn order(this: &Live<'_>, frame: Value) -> Done<()> {
    if this.field("handed_off").await? {
        return Err(refusal("runtime_draining"));
    }
    tell(this, "control", [frame]).await
}

/// Sends the signal to the program itself. The gateway can hold only the starter in front of it.
async fn signal_worker(this: &Live<'_>, kill: bool) -> Done<()> {
    let worker: Option<Tuple<(Value, Value)>> = this.field("worker").await?;
    let Some(Tuple {
        items: (pid, birth),
    }) = worker
    else {
        return Ok(());
    };
    if pid == this.field::<Value>("process.pid").await? {
        return Ok(());
    }
    let program = this.other("psutil:Process").part_of("", [&pid]).await?;
    let find = "hermes_cli.process_identity:worker_birth";
    if this.function::<Value>(find, [&program]).await? == birth {
        let signal = if kill { "kill" } else { "terminate" };
        program.make(signal, ()).await?;
    }
    Ok(())
}

/// Sends the signal to the program and to all that it started. This works only while it leads its group.
async fn signal_group(this: &Live<'_>, kill: bool) -> Done<()> {
    let system: String = this
        .other("gateway.session_managed_worker:os.name")
        .field("")
        .await?;
    if system != "nt" && is_running(this).await? {
        let pid: i64 = this.field("process.pid").await?;
        let send = async {
            if this.function::<i64>("os:getpgid", [pid]).await? != pid {
                return Ok::<_, HermesError>(false);
            }
            let signal = if kill { "SIGKILL" } else { "SIGTERM" };
            let signal = Object::name(&format!("signal:{signal}"));
            this.function::<()>("os:killpg", (pid, signal)).await?;
            Ok(true)
        };
        match send.await {
            Err(error)
                if ["ProcessLookupError", "PermissionError"].contains(&error.class_name()) => {}
            is_sent => {
                if is_sent? {
                    return Ok(());
                }
            }
        }
    }
    let signal = if kill {
        "process.kill"
    } else {
        "process.terminate"
    };
    this.make(signal, ()).await.map(drop)
}

async fn is_running(this: &Live<'_>) -> Done<bool> {
    Ok(this.make("process.poll", ()).await?.is_none())
}

/// Ends the pipe for the orders, if no write uses it. Otherwise this write ends it.
async fn end_orders(this: &Live<'_>) -> Done<()> {
    let now = json!({"blocking": false});
    if !this
        .call_named::<bool>("write_lock.acquire", (), now)
        .await?
    {
        return Ok(());
    }
    let done = tell(this, "_hang_up", ()).await;
    tell(this, "write_lock.release", ()).await?;
    done
}

/// Waits a short time for a thread, if there is one.
async fn join(this: &Live<'_>, name: &str) -> Done<bool> {
    let Some(thread) = this.child(name).await? else {
        return Ok(false);
    };
    let limit = json!({"timeout": 5});
    thread.make_named("join", (), limit).await?;
    Ok(true)
}

async fn join_writer(this: &Live<'_>) -> Done<()> {
    if this.child("writer.ident").await?.is_some() {
        join(this, "writer").await?;
    }
    Ok(())
}

async fn join_reader(this: &Live<'_>) -> Done<()> {
    if !join(this, "reader").await? {
        tell(this, "process.stdout.close", ()).await?;
    }
    Ok(())
}

async fn close(this: &Live<'_>) -> Done<()> {
    tell(this, "closed.set", ()).await?;
    // A reader that waits for the next question ends now. One that reads ends with the pipe.
    tell(this, "_demand.release", ()).await?;
    let signal = async |method: &str, kill: bool| {
        this.call_named::<()>(method, (), json!({"kill": kill}))
            .await
    };
    if is_running(this).await? {
        signal("_signal_worker", false).await?;
        signal("_signal_group", false).await?;
    }
    let limit = json!({"timeout": 5});
    match this.make_named("process.wait", (), limit.clone()).await {
        Err(error) if error.is(LATE) => {
            signal("_signal_worker", true).await?;
            signal("_signal_group", true).await?;
            match this.make_named("process.wait", (), limit).await {
                Err(error) if error.is(LATE) => {}
                done => done.map(drop)?,
            }
        }
        done => {
            done?;
            signal("_signal_worker", true).await?;
        }
    }
    join_writer(this).await?;
    tell(this, "process.stdin.close", ()).await?;
    join_reader(this).await?;
    if !join(this, "stderr_drain").await?
        && let Some(errors) = this.child("process.stderr").await?
    {
        tell(&errors, "close", ()).await?;
    }
    Ok(())
}

/// What a turn has in the program of the gateway, and what its own program must set too: that it runs without a
/// person, that it may run each command, and what the person sees.
async fn turn_scope(call: &Call) -> Done<()> {
    let frame = Live::argument(call, "frame");
    let policy = frame.part_of("__getitem__", ["policy"]).await?;
    let request: Option<String> = policy.call("get", ["request_json"]).await?;
    let request = request
        .filter(|text| !text.is_empty())
        .unwrap_or("{}".into());
    let bad = || HermesError::new("builtins:ValueError", BAD);
    let request: Dictionary = serde_json::from_str(&request).map_err(|_| bad())?;
    let turn = request.value("turn_v1");
    if turn.is_null() {
        return give(call).await;
    }
    let turn = Dictionary::of(&turn).ok_or_else(bad)?;
    if let Some(kind) = turn.named("automation_kind") {
        let kinds = frame.other("gateway.response_filters:MACHINERY_DISPLAY_KINDS");
        if !kind.is_string() || !kinds.call::<bool>("__contains__", [PlainRef(kind)]).await? {
            return Err(bad());
        }
    }
    let flag = |name: &str| turn.value(name) == true;
    if !is_right(&turn) {
        return Err(bad());
    }
    let restored = async |key: &str, with: &str| match turn.named(key) {
        None => Ok(None),
        Some(value) => match frame.made_by(with, [PlainRef(value)]).await {
            Err(error) if error.is("persistence.core.errors:AuthorityRefusal") => {
                Err(bad().because(&error))
            }
            restored => restored,
        },
    };
    let surface = restored("surface_v1", "gateway.session_surface:restore_surface").await?;
    let display = restored("display_v1", "gateway.session_display:restore_display").await?;
    if flag("yolo") {
        let route = frame.part_of("__getitem__", ["route"]).await?;
        frame
            .made_by("approval.gate:enable_session_yolo", [route])
            .await?;
    }
    let scope = frame.part_of("__getitem__", ["scope"]).await?;
    let id: String = scope.call("__getitem__", ["execution_id"]).await?;
    let admission = id.strip_prefix("admission-worker:").unwrap_or(&id);
    let admission = [("agent.reply_delivery:reply_admission", admission.into())];
    let work = give_with(call, &admission);
    let shown = frame.other("gateway.session_display:display_turn_scope");
    let shown = shown.within("", (&id, display), work);
    let seen = frame.other("gateway.session_surface:surface_turn_scope");
    let seen = seen.within("", [surface], shown);
    let finite = frame.other("gateway.session_finite:finite_turn_scope");
    let flags = (flag("finite"), flag("unattended"), flag("hermes_launched"));
    finite.within("", flags, seen).await
}

/// Whether the turn has the flags that it must have, and no other ones.
fn is_right(turn: &Dictionary) -> bool {
    const OTHER: [&str; 3] = ["surface_v1", "display_v1", "automation_kind"];
    const FLAGS: [&str; 4] = ["finite", "unattended", "yolo", "hermes_launched"];
    let is_one = |key: &Value, names: &[&str]| key.as_str().is_some_and(|key| names.contains(&key));
    let mut flags = turn.0.iter().filter(|(key, _)| !is_one(key, &OTHER));
    FLAGS[..3].iter().all(|name| turn.has(name))
        && flags.all(|(key, value)| is_one(key, &FLAGS) && value.is_boolean())
        && !(turn.value("unattended") == true && turn.value("finite") == false)
        && turn
            .named("hermes_launched")
            .is_none_or(|is_own| *is_own == true)
}
