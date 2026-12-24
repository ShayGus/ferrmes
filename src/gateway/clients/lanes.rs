//! The requests of one client. They wait in lanes, so that a slow request does not stop all others:
//!
//! * most requests go one after the other, in the order in which they came;
//! * a stop or a correction has a lane of its own, and does not wait for a slow request;
//! * some requests only read, and a few of them run at the same time;
//! * a request for a profile that still starts waits for that start.
//!
//! When a lane does not move for a minute, the connection ends, and the client connects again.

use std::slice;

use serde::Serialize;
use serde_json::{Value, json};

use super::{log, log_error, own};
use crate::gateway::{
    access::ask::must,
    busy::{NONE, made},
    commands::step::{Step, except},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Set, Tuple},
    },
    turn::tools::set_all,
};

pub(super) const SEND_FAILED: &str = "tui_gateway.ws:_SendFailed";
const STALLED: &str = "tui_gateway.ws:_LaneStalled";
const FIRST: &str = "FIRST_COMPLETED";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.ws:_answers_open_request",
        |call, req: Value| async {
            let any = Live::argument(call, "req");
            if !req.is_object() {
                return Ok(json!(false));
            }
            let methods: Set<Value> = own(&any, "_WS_ANSWER_METHODS").field("").await?;
            if methods.items.contains(&req["method"]) {
                return Ok(json!(true));
            }
            any.function("tui_gateway.server_requests:is_response_frame", [&any])
                .await
        }
    ),
    flow!("tui_gateway.ws:_cancelling", |call| async {
        let task = Live::name(call, "tui_gateway.ws:asyncio.current_task");
        let Some(task) = this_task(&task).await? else {
            return Ok(false);
        };
        Ok(task.call::<i64>("cancelling", NONE).await? > 0)
    }),
    flow!(
        "tui_gateway.ws:_settle",
        |call, cancel: bool, bounded: bool| async {
            settle(&Live::argument(call, "tasks"), cancel, bounded).await
        }
    ),
    flow!("tui_gateway.ws:_WSDispatchLanes.__init__", |call| async {
        begin(&Live::argument(call, "self")).await
    }),
    flow!("tui_gateway.ws:_WSDispatchLanes._fail", |call| async {
        let end = Live::argument(call, "self.send_failed");
        if !end.call::<bool>("done", NONE).await? {
            end.call::<()>("set_result", [Value::Null]).await?;
        }
        Ok(())
    }),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes.reply",
        |call, msg: Value, args: Value| async {
            let lanes = Live::argument(call, "self");
            let client = lanes.part("transport").await?;
            if client.call("write_async", [lanes.given("frame")]).await? {
                return Ok(());
            }
            if !lanes.field("lane_stalled").await? {
                lanes
                    .set("disconnect_reason", lanes.given("reason"))
                    .await?;
            }
            add_one(&lanes, "send_failures").await?;
            let mut line = vec![msg];
            if let Some(Value::Array(args)) = args.get("$tuple") {
                line.extend_from_slice(args);
            }
            log(&lanes, "warning", line).await?;
            Err(raised(&lanes, SEND_FAILED).await?)
        }
    ),
    plain!(
        "tui_gateway.ws:_WSDispatchLanes.error",
        &[],
        |call, code: Value, message: Value, req_id: Value| json!({
            "jsonrpc": "2.0", "error": {"code": code, "message": message}, "id": req_id,
        })
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes.dispatch_one",
        |call| async { answer(&Live::argument(call, "self")).await }
    ),
    flow!("tui_gateway.ws:_WSDispatchLanes.start", |call| async {
        let lanes = Live::argument(call, "self");
        let first = start(&lanes, "_dispatch_loop", NONE).await?;
        lanes.set("dispatcher", first).await?;
        let second = start(&lanes, "_dispatch_control_loop", NONE).await?;
        lanes.set("control_dispatcher", second).await
    }),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._dispatch_concurrent_read",
        |call| async {
            let lanes = Live::argument(call, "self");
            let work = async {
                let task = this_task(&own(&lanes, "asyncio.current_task")).await?;
                lanes.call::<()>("started_reads.add", [task]).await?;
                let result = lanes.call("dispatch_one", [lanes.given("req")]).await;
                tell_failure(&lanes, result).await
            };
            lanes.hold("concurrent_read_slots", work).await
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._finish_concurrent_read",
        |call| async {
            let lanes = Live::argument(call, "self");
            let task = lanes.given("task");
            lanes.call::<()>("read_admission.release", NONE).await?;
            for all in ["concurrent_reads.discard", "started_reads.discard"] {
                lanes.call::<()>(all, [&task]).await?;
            }
            match task.call::<Value>("result", NONE).await {
                Err(error) if error.is(SEND_FAILED) || is_cancelled(&error) => Ok(()),
                result => result.map(drop),
            }
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._dispatch_after_start",
        |call, key: String| async {
            let lanes = Live::argument(call, "self");
            let result = after_start(&lanes, &key).await;
            let result = match result {
                Err(error) if error.is(SEND_FAILED) => lanes.call("_fail", NONE).await,
                result => result,
            };
            lanes
                .call::<Value>("held_waiting.pop", (&key, Value::Null))
                .await?;
            lanes.call::<()>("held_dropped.discard", [&key]).await?;
            lanes.call::<Value>("held.pop", [&key]).await?;
            result
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._hold_for_profile_start",
        |call| async { hold_back(&Live::argument(call, "self")).await }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._next_request",
        |call| async {
            let lanes = Live::argument(call, "self");
            let next = ensure(&lanes, lanes.later("pending.get", NONE).await?).await?;
            let end = lanes.part("send_failed").await?;
            wait(&lanes, &[&next, &end], None).await?;
            if !next.call::<bool>("done", NONE).await? {
                next.call::<Value>("cancel", NONE).await?;
            } else if !end.call::<bool>("done", NONE).await? {
                return next.make("result", NONE).await;
            }
            lanes.child("stop").await
        }
    ),
    plain!(
        "tui_gateway.ws:_WSDispatchLanes._params",
        &[],
        |call, req: Value| match req.get("params") {
            Some(params) if params.is_object() => params.clone(),
            _ => json!({}),
        }
    ),
    plain!(
        "tui_gateway.ws:_WSDispatchLanes._any_socket_read",
        &[":_WS_CONCURRENT_READ_METHODS"],
        |call, method: Value, params: Value| {
            let reads: Set<Value> = call.need(":_WS_CONCURRENT_READ_METHODS")?;
            is_any_read(&reads, &method, &params)
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._concurrent_read",
        |call, req: Value, method: Value| async {
            let lanes = Live::argument(call, "self");
            may_run_beside(&lanes, &req["params"], &method).await
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._runs_beside",
        |call, req: Value, method: Value| async {
            let lanes = Live::argument(call, "self");
            runs_beside(&lanes, &req["params"], &method).await
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._dispatch_loop",
        |call| async { in_order(&Live::argument(call, "self")).await }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._dispatch_control_loop",
        |call| async {
            let lanes = Live::argument(call, "self");
            loop {
                let request = lanes.make("control_pending.get", NONE).await?;
                if is_stop(&lanes, request.as_ref()).await? {
                    return Ok(());
                }
                let done = one_at_a_time(&lanes, request.as_ref(), "active_control_req").await;
                match done {
                    Err(error) if error.is(SEND_FAILED) => return lanes.call("_fail", NONE).await,
                    done => done?,
                }
            }
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes.queue_request",
        |call| async { queue(&Live::argument(call, "self")).await }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes.bounded_park",
        |call| async { wait_for_room(&Live::argument(call, "self")).await }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._trip_watchdog",
        |call, stage: String, elapsed: f64| async {
            give_up(&Live::argument(call, "self"), &stage, elapsed).await
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes.unless_failed",
        |call| async {
            let lanes = Live::argument(call, "self");
            let main = lanes.part("dispatcher").await?;
            let step = ensure(&lanes, lanes.given("aw")).await?;
            let result = async {
                let end = lanes.part("send_failed").await?;
                wait(&lanes, &[&step, &main, &end], None).await?;
                if step.call("done", NONE).await? {
                    return step.make("result", NONE).await;
                }
                Err(raised(&lanes, SEND_FAILED).await?)
            }
            .await;
            step.call::<Value>("cancel", NONE).await?;
            result
        }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._client_left",
        |call| async {
            let lanes = Live::argument(call, "self");
            lanes.call::<()>("client_gone.set", NONE).await?;
            let waits = lanes.part("held_waiting").await?;
            for key in keys(&waits).await? {
                let start = waits.part_of("get", [&key]).await?;
                if !start.call::<bool>("is_set", NONE).await? {
                    lanes.call::<()>("held_dropped.add", [&key]).await?;
                }
            }
            Ok(())
        }
    ),
    flow!("tui_gateway.ws:_WSDispatchLanes.shutdown", |call| async {
        shut_down(&Live::argument(call, "self")).await
    }),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._end_dispatcher",
        |call, stalled: bool| async { end_main(&Live::argument(call, "self"), stalled).await }
    ),
    flow!(
        "tui_gateway.ws:_WSDispatchLanes._end_control",
        |call, stalled: bool| async { end_control(&Live::argument(call, "self"), stalled).await }
    ),
];

/// An error of this module without a text.
pub(super) async fn raised(any: &Live<'_>, class: &str) -> Step<HermesError> {
    let error = any.other(class).part_of("", NONE).await?;
    Ok(HermesError::made(class, &error))
}

/// Whether the client is gone or a lane does not move. Both end the connection without an error.
pub(super) fn is_end(error: &HermesError) -> bool {
    error.is(SEND_FAILED) || error.is(STALLED)
}

pub(super) async fn add_one(of: &Live<'_>, name: &str) -> Step<()> {
    let number: i64 = of.field(name).await?;
    of.set(name, number + 1).await
}

fn is_cancelled(error: &HermesError) -> bool {
    error.class_name() == "CancelledError"
}

async fn this_task<'a>(current: &Live<'a>) -> Step<Option<Live<'a>>> {
    // The task must stay a task here. Python would wait for it.
    current.later("", NONE).await
}

/// Starts a method of the lanes as a task.
async fn start<'a>(lanes: &Live<'a>, method: &str, args: impl Serialize) -> Step<Live<'a>> {
    let work = lanes.later(method, args).await?;
    must(own(lanes, "asyncio.create_task").later("", [work]).await?)
}

async fn ensure<'a>(any: &Live<'a>, work: impl Serialize) -> Step<Live<'a>> {
    must(own(any, "asyncio.ensure_future").later("", [work]).await?)
}

/// Waits until one of the tasks ends. The answer is `false` when the time was over before.
async fn wait(any: &Live<'_>, tasks: &[&Live<'_>], most: Option<Value>) -> Step<bool> {
    let named = json!({"timeout": most, "return_when": FIRST});
    let wait = own(any, "asyncio.wait");
    let result = wait.part_of_named("", [tasks], named).await?;
    let done = result.item(0).await?;
    match done {
        Some(done) => done.is_true().await,
        None => Ok(false),
    }
}

/// Waits for the end of these tasks. Their errors are not for the caller.
async fn settle(tasks: &Live<'_>, cancel: bool, bounded: bool) -> Step<()> {
    let all = tasks.items().await?;
    if cancel {
        for task in &all {
            task.call::<Value>("cancel", NONE).await?;
        }
    }
    if all.is_empty() {
        return Ok(());
    }
    if bounded {
        return wait_a_moment(tasks, &all).await;
    }
    let named = json!({"return_exceptions": true});
    let gather = own(tasks, "asyncio.gather");
    gather.part_of_named("", all, named).await.map(drop)
}

/// A lane that does not move gets a moment for its end, and nobody waits longer.
async fn wait_a_moment(any: &Live<'_>, tasks: &[Live<'_>]) -> Step<()> {
    let most: Value = own(any, "_WS_STALLED_DRAIN_WAIT_S").field("").await?;
    let named = json!({"timeout": most});
    own(any, "asyncio.wait")
        .part_of_named("", [tasks], named)
        .await
        .map(drop)
}

async fn begin(lanes: &Live<'_>) -> Step<()> {
    let limits = [
        "_WS_DISPATCH_QUEUE_MAX",
        "_WS_CONTROL_QUEUE_MAX",
        "_WS_CONCURRENT_READ_LIMIT",
        "_WS_WAITING_READ_LIMIT",
    ];
    let mut most = Vec::new();
    for name in limits {
        most.push(own(lanes, name).field::<i64>("").await?);
    }
    let &[queue, control, reads, waiting] = most.as_slice() else {
        return Ok(());
    };
    let main = own(lanes, "asyncio.get_running_loop");
    let end = main
        .part_of("", NONE)
        .await?
        .later("create_future", NONE)
        .await?;
    let room = |size: i64| made("asyncio:Semaphore", &[size]);
    let set = || made("builtins:set", &NONE);
    let none = Value::Null;
    let rows = [
        ("peer", json!(lanes.given("peer"))),
        ("transport", none.clone()),
        ("authority_connection", none.clone()),
        ("disconnect_reason", "not_connected".into()),
        ("lane_stalled", false.into()),
        ("dispatch_crashes", 0.into()),
        ("send_failures", 0.into()),
        ("pending", made("asyncio:Queue", &[queue])),
        ("control_pending", made("asyncio:Queue", &[control])),
        ("dispatcher", none.clone()),
        ("control_dispatcher", none.clone()),
        ("active_serial_req", none.clone()),
        ("active_control_req", none),
        ("concurrent_reads", set()),
        ("started_reads", set()),
        ("concurrent_read_slots", room(reads)),
        ("read_admission", room(reads + waiting)),
        ("send_failed", json!(end)),
        ("stop", made("builtins:object", &NONE)),
        ("held", json!({})),
        ("held_lanes", set()),
        ("held_room", room(queue)),
        ("client_gone", made("asyncio:Event", &NONE)),
        ("held_waiting", json!({})),
        ("held_dropped", set()),
        ("_received_at", json!({})),
        ("_receipt_seq", made("itertools:count", &[1])),
    ];
    set_all(lanes, &rows).await
}

/// The number and the method of a request.
async fn head(request: Option<&Live<'_>>) -> Step<(Value, Value)> {
    if let Some(request) = request
        && request.is_one_of(&["builtins:dict"]).await?
    {
        let number = request.call("get", ["id"]).await?;
        return Ok((number, request.call("get", ["method"]).await?));
    }
    Ok((Value::Null, Value::Null))
}

/// When the client sent the request, for a request whose place in time counts.
struct Receipt {
    at: Value,
    number: Value,
}

async fn take_receipt(lanes: &Live<'_>, request: &Live<'_>) -> Step<Receipt> {
    let nothing = Receipt {
        at: Value::Null,
        number: 0.into(),
    };
    let Some(all) = lanes.child("_received_at").await? else {
        return Ok(nothing);
    };
    if !request.is_one_of(&["builtins:dict"]).await? {
        return Ok(nothing);
    }
    let key = made("builtins:id", &[request]);
    let receipt: Value = all.call("pop", (key, Value::Null)).await?;
    Ok(match receipt["$tuple"].as_array().map(Vec::as_slice) {
        Some([at, number]) => Receipt {
            at: at.clone(),
            number: number.clone(),
        },
        _ => Receipt {
            at: receipt,
            ..nothing
        },
    })
}

/// Does one request and writes its answer. A long one gives no answer here, because its thread writes the answer
/// itself.
async fn answer(lanes: &Live<'_>) -> Step<()> {
    let request = lanes.given("req");
    let (id, method) = head(Some(&request)).await?;
    let client = lanes.part("transport").await?;
    let receipt = take_receipt(lanes, &request).await?;
    let gateway = lanes.child("authority_connection").await?;
    let work = async {
        let args = (gateway, &request, &method, client);
        own(lanes, "_dispatch_request").make("", args).await
    };
    let time = own(lanes, "presence_receipt_time");
    let result = time.within("", (receipt.at, receipt.number), work).await;
    let peer: Value = lanes.field("peer").await?;
    let (frame, reason, form) = match except(result)? {
        Ok(None) => return Ok(()),
        Ok(Some(frame)) => (
            json!(frame),
            "send_failed_after_response",
            "ws response send failed peer=%s id=%s method=%s",
        ),
        Err(error) => {
            add_one(lanes, "dispatch_crashes").await?;
            let form = "ws dispatch crash peer=%s id=%s method=%s";
            log_error(lanes, "error", (form, &peer, &id, &method), &error).await?;
            let frame = lanes
                .call::<Value>("error", (-32603, "internal error", &id))
                .await?;
            (
                frame,
                "send_failed_after_dispatch_crash",
                "ws dispatch-crash reply send failed peer=%s id=%s method=%s",
            )
        }
    };
    lanes
        .call("reply", (frame, reason, form, peer, id, method))
        .await
}

/// An answer that did not go out ends the connection, from each lane.
async fn tell_failure(lanes: &Live<'_>, result: Step<()>) -> Step<()> {
    if result.as_ref().is_err_and(|error| error.is(SEND_FAILED)) {
        lanes.call::<()>("_fail", NONE).await?;
    }
    result
}

/// Does the requests that waited for the start of a profile, in their order.
async fn after_start(lanes: &Live<'_>, key: &str) -> Step<()> {
    let mut waits = Vec::new();
    for event in [lanes.given("started"), lanes.part("client_gone").await?] {
        waits.push(ensure(lanes, event.later("wait", NONE).await?).await?);
    }
    let most: Value = own(lanes, "_WS_PROFILE_START_WAIT_S").field("").await?;
    let tasks: Vec<_> = waits.iter().collect();
    let result = wait(lanes, &tasks, Some(most)).await;
    for task in &waits {
        task.call::<Value>("cancel", NONE).await?;
    }
    result?;
    // The requests run from here on, also when the client leaves now.
    lanes.call::<Value>("held_waiting.pop", [key]).await?;
    let frames = lanes.part_of("held.__getitem__", [key]).await?;
    if lanes.call("held_dropped.__contains__", [key]).await? {
        for _ in 0..frames.length().await? {
            lanes.call::<()>("held_room.release", NONE).await?;
        }
        frames.call::<()>("clear", NONE).await?;
    }
    while frames.is_true().await? {
        let request = frames.item(0).await?;
        lanes.call::<()>("dispatch_one", [request]).await?;
        frames.call::<Value>("popleft", NONE).await?;
        lanes.call::<()>("held_room.release", NONE).await?;
    }
    Ok(())
}

/// Puts a request aside when its profile still starts.
async fn hold_back(lanes: &Live<'_>) -> Step<bool> {
    let Some(gateway) = lanes.child("authority_connection").await? else {
        return Ok(false);
    };
    let request = lanes.given("req");
    let held = lanes.part("held").await?;
    let ask = async || {
        gateway
            .make("awaits_profile_start", (&request, &held))
            .await
    };
    if ask().await?.is_none() {
        return Ok(false);
    }
    park(lanes, "held_room.acquire", Vec::new()).await?;
    // The start can be over now. Then the request goes behind the ones that its lane did already.
    let Some(place) = ask().await? else {
        lanes.call::<()>("held_room.release", NONE).await?;
        return Ok(false);
    };
    let key: String = place.value(0).await?;
    if held.call("__contains__", [&key]).await? {
        let frames = held.part_of("get", [&key]).await?;
        frames.call::<()>("append", [request]).await?;
        return Ok(true);
    }
    held.put("", &key, made("collections:deque", &[[request]]))
        .await?;
    let started = place.part_of("__getitem__", [1]).await?;
    lanes.put("held_waiting", &key, &started).await?;
    if lanes.call("client_gone.is_set", NONE).await? && !started.call("is_set", NONE).await? {
        lanes.call::<()>("held_dropped.add", [&key]).await?;
    }
    let lane = start(lanes, "_dispatch_after_start", (&key, started)).await?;
    lanes.call::<()>("held_lanes.add", [&lane]).await?;
    let forget = lanes.part("held_lanes.discard").await?;
    lane.call::<Value>("add_done_callback", [forget]).await?;
    Ok(true)
}

fn is_any_read(reads: &Set<Value>, method: &Value, params: &Value) -> bool {
    reads.items.contains(method) || (method == "model.options" && params["picker_usage"] == true)
}

async fn is_any_socket_read(lanes: &Live<'_>, method: &Value, params: &Value) -> Step<bool> {
    let reads: Set<Value> = own(lanes, "_WS_CONCURRENT_READ_METHODS").field("").await?;
    Ok(is_any_read(&reads, method, params))
}

/// Whether the request only reads, so that it can run at the same time as others.
async fn may_run_beside(lanes: &Live<'_>, params: &Value, method: &Value) -> Step<bool> {
    if is_any_socket_read(lanes, method, params).await? {
        return Ok(true);
    }
    if lanes.child("authority_connection").await?.is_none() {
        return Ok(false);
    }
    let reads: Set<Value> = own(lanes, "_WS_OWNER_READ_METHODS").field("").await?;
    Ok(reads.items.contains(method) && params["refresh"] != true)
}

/// Whether it really can, now that all requests before it have started. The first request of a chat that is not open
/// here writes something, so it keeps its place.
async fn runs_beside(lanes: &Live<'_>, params: &Value, method: &Value) -> Step<bool> {
    let gateway = lanes.child("authority_connection").await?;
    if let Some(gateway) = &gateway {
        let args = (lanes.given("req"), lanes.part("held").await?);
        if gateway.make("awaits_profile_start", args).await?.is_some() {
            return Ok(false);
        }
    }
    if is_any_socket_read(lanes, method, params).await? {
        return Ok(true);
    }
    let chat = &params["session_id"];
    let Some(gateway) = gateway.filter(|_| is_true(chat)) else {
        return Ok(true);
    };
    let Some(target) = gateway.make("serving_connection", [params]).await? else {
        return Ok(false);
    };
    match target.child("authority.sessions").await? {
        Some(chats) => chats.call("__contains__", [chat]).await,
        None => Ok(false),
    }
}

async fn is_stop(lanes: &Live<'_>, request: Option<&Live<'_>>) -> Step<bool> {
    match request {
        Some(request) => request.same(&lanes.part("stop").await?).await,
        None => Ok(false),
    }
}

/// Does a request, and its number is in the field until it ends. The log of a lane that does not move needs it.
async fn one_at_a_time(lanes: &Live<'_>, request: Option<&Live<'_>>, active: &str) -> Step<()> {
    let head = head(request).await?;
    lanes.set(active, Tuple { items: head }).await?;
    let done = lanes.call("dispatch_one", [request]).await;
    lanes.set(active, Value::Null).await?;
    done
}

async fn in_order(lanes: &Live<'_>) -> Step<()> {
    loop {
        let request = lanes.make("_next_request", NONE).await?;
        let request = request.as_ref();
        if is_stop(lanes, request).await? {
            return Ok(());
        }
        let (_, method) = head(request).await?;
        if lanes.call("_concurrent_read", (request, &method)).await? {
            if lanes.call("_runs_beside", (request, &method)).await? {
                let task = start(lanes, "_dispatch_concurrent_read", [request]).await?;
                lanes.call::<()>("concurrent_reads.add", [&task]).await?;
                let end = lanes.part("_finish_concurrent_read").await?;
                task.call::<Value>("add_done_callback", [end]).await?;
                continue;
            }
            lanes.call::<()>("read_admission.release", NONE).await?;
        }
        if lanes.call("_hold_for_profile_start", [request]).await? {
            continue;
        }
        one_at_a_time(lanes, request, "active_serial_req").await?;
    }
}

/// Puts a new request in its lane. The client waits while the lane is full.
async fn queue(lanes: &Live<'_>) -> Step<()> {
    let request = lanes.given("req");
    if own(lanes, "_answers_open_request")
        .call("", [&request])
        .await?
    {
        return lanes.call("dispatch_one", [request]).await;
    }
    let (_, method) = head(Some(&request)).await?;
    let receipts = lanes.child("_received_at").await?;
    let mut written = None;
    if let (Some(receipts), Some(at)) = (receipts, lanes.given_or_none("received_at"))
        && has(lanes, "_WS_RECEIPT_METHODS", &method).await?
    {
        let number: Value = match lanes.child("_receipt_seq").await? {
            Some(numbers) => lanes.function("builtins:next", [numbers]).await?,
            None => 0.into(),
        };
        let key: Value = lanes.function("builtins:id", [&request]).await?;
        let receipt = made("builtins:tuple", &((at, number),));
        receipts.put("", &key, receipt).await?;
        written = Some((receipts, key));
    }
    let done = choose_lane(lanes, &request, &method).await;
    if let (Err(_), Some((receipts, key))) = (&done, written) {
        receipts.call::<Value>("pop", (key, Value::Null)).await?;
    }
    done
}

async fn has(any: &Live<'_>, methods: &str, method: &Value) -> Step<bool> {
    let methods: Set<Value> = own(any, methods).field("").await?;
    Ok(methods.items.contains(method))
}

async fn choose_lane(lanes: &Live<'_>, request: &Live<'_>, method: &Value) -> Step<()> {
    if has(lanes, "_WS_CONTROL_METHODS", method).await? {
        return park(lanes, "control_pending.put", vec![json!(request)]).await;
    }
    if lanes.call("_concurrent_read", (request, method)).await? {
        park(lanes, "read_admission.acquire", Vec::new()).await?;
    }
    park(lanes, "pending.put", vec![json!(request)]).await
}

async fn park(lanes: &Live<'_>, method: &str, args: Vec<Value>) -> Step<()> {
    let room = lanes.later(method, args).await?;
    lanes
        .call::<Value>("bounded_park", (room, method))
        .await
        .map(drop)
}

/// Waits for room in a lane, but not for ever.
async fn wait_for_room<'a>(lanes: &Live<'a>) -> Step<Option<Live<'a>>> {
    let main = lanes.part("dispatcher").await?;
    let clock = own(lanes, "time.monotonic");
    let start: f64 = clock.call("", NONE).await?;
    let step = ensure(lanes, lanes.given("aw")).await?;
    let result = async {
        let end = lanes.part("send_failed").await?;
        let mut tasks = vec![&step, &end];
        let this = this_task(&own(lanes, "asyncio.current_task")).await?;
        let is_main = match &this {
            Some(this) => this.same(&main).await?,
            None => false,
        };
        if !is_main {
            tasks.push(&main);
        }
        let most: Value = own(lanes, "_WS_READER_PARK_DEADLINE_S").field("").await?;
        let is_done = wait(lanes, &tasks, Some(most)).await?;
        if step.call("done", NONE).await? {
            return step.make("result", NONE).await;
        }
        if is_done {
            return Err(raised(lanes, SEND_FAILED).await?);
        }
        let now: f64 = clock.call("", NONE).await?;
        let args = (lanes.given("stage"), now - start);
        lanes.call::<()>("_trip_watchdog", args).await?;
        Err(raised(lanes, STALLED).await?)
    }
    .await;
    step.call::<Value>("cancel", NONE).await?;
    result
}

/// Ends the connection because a lane does not move.
async fn give_up(lanes: &Live<'_>, stage: &str, elapsed: f64) -> Step<()> {
    // This comes before the first wait. An answer that fails while the socket closes must not change it.
    lanes.set("lane_stalled", true).await?;
    let reason = "dispatch_lane_stalled";
    lanes.set("disconnect_reason", reason).await?;
    let (active, queue) = if stage == "control_pending.put" {
        ("active_control_req", "control_pending.qsize")
    } else {
        ("active_serial_req", "pending.qsize")
    };
    let waiting: i64 = lanes.call(queue, NONE).await?;
    let active: Value = lanes.field(active).await?;
    let (id, method) = (&active["$tuple"][0], &active["$tuple"][1]);
    let peer = str_of(&lanes.field("peer").await?);
    let line = format!(
        "ws dispatch lane stalled peer={peer} stage={stage} elapsed={elapsed:.2}s queue_depth={waiting} \
         head_method={} head_id={} — closing",
        str_of(method),
        str_of(id)
    );
    log(lanes, "warning", ["%s", &line]).await?;
    lanes.call::<()>("_fail", NONE).await?;
    if let Some(client) = lanes.child("transport").await? {
        client.call::<()>("close", NONE).await?;
        let args = (1011, "dispatch lane stalled");
        client.call::<()>("_close_socket", args).await?;
    }
    Ok(())
}

async fn keys(of: &Live<'_>) -> Step<Vec<String>> {
    of.function("builtins:list", [of]).await
}

async fn is_cancelling(lanes: &Live<'_>) -> Step<bool> {
    own(lanes, "_cancelling").call("", NONE).await
}

/// Ends each lane. The requests that came before the client left still get done, but not when the gateway stops or
/// when a lane does not move.
async fn shut_down(lanes: &Live<'_>) -> Step<()> {
    lanes.call::<()>("_client_left", NONE).await?;
    let stalled: bool = lanes.field("lane_stalled").await?;
    let at_once = stalled || is_cancelling(lanes).await?;
    lanes.call::<()>("_end_dispatcher", [stalled]).await?;
    lanes.call::<()>("_end_control", [stalled]).await?;
    if let Some(receipts) = lanes.child("_received_at").await? {
        receipts.call::<()>("clear", NONE).await?;
    }
    let reads = lanes.part("concurrent_reads").await?;
    for read in reads.items().await? {
        if at_once || !lanes.call("started_reads.__contains__", [&read]).await? {
            read.call::<Value>("cancel", NONE).await?;
        }
    }
    let settle = own(lanes, "_settle");
    let named = |cancel: bool| json!({"cancel": cancel, "bounded": stalled});
    settle.call_named::<()>("", [reads], named(false)).await?;
    let held = lanes.part("held_lanes").await?;
    let cancel = at_once || is_cancelling(lanes).await?;
    settle.call_named("", [held], named(cancel)).await
}

async fn end_main(lanes: &Live<'_>, stalled: bool) -> Step<()> {
    let Some(main) = lanes.child("dispatcher").await? else {
        return Ok(());
    };
    if stalled {
        main.call::<Value>("cancel", NONE).await?;
        wait_a_moment(lanes, slice::from_ref(&main)).await?;
    } else {
        if is_cancelling(lanes).await? {
            main.call::<Value>("cancel", NONE).await?;
        } else {
            let stop = lanes.part("stop").await?;
            let last = lanes.later("pending.put", [stop]).await?;
            match lanes.call::<Value>("unless_failed", [last]).await {
                Err(error) if error.is(SEND_FAILED) => {}
                result => result.map(drop)?,
            }
        }
        own(lanes, "asyncio.wait")
            .part_of("", [[&main]])
            .await
            .map(drop)?;
    }
    let known = [SEND_FAILED, STALLED];
    tell_error(lanes, &main, "ws dispatcher failed peer=%s", &known).await
}

/// The error of a lane that ended goes to the log, if it is not one of the known ones.
async fn tell_error(lanes: &Live<'_>, lane: &Live<'_>, form: &str, known: &[&str]) -> Step<()> {
    if !lane.call("done", NONE).await? || lane.call("cancelled", NONE).await? {
        return Ok(());
    }
    let Some(error) = lane.make("exception", NONE).await? else {
        return Ok(());
    };
    if error.is_one_of(known).await? {
        return Ok(());
    }
    let named = json!({"exc_info": error});
    let peer = lanes.child("peer").await?;
    own(lanes, "_log")
        .call_named("error", (form, peer), named)
        .await
}

async fn end_control(lanes: &Live<'_>, stalled: bool) -> Step<()> {
    let Some(control) = lanes.child("control_dispatcher").await? else {
        return Ok(());
    };
    if stalled || is_cancelling(lanes).await? {
        control.call::<Value>("cancel", NONE).await?;
    } else {
        let stop = lanes.part("stop").await?;
        match lanes.call("control_pending.put_nowait", [stop]).await {
            Err(error) if error.class_name() == "QueueFull" => {}
            result => result?,
        }
        let most: Value = own(lanes, "_WS_CONTROL_DRAIN_WAIT_S").field("").await?;
        let named = json!({"timeout": most});
        own(lanes, "asyncio.wait")
            .part_of_named("", [[&control]], named)
            .await?;
        if !control.call("done", NONE).await? {
            control.call::<Value>("cancel", NONE).await?;
        }
    }
    // The error of a task is there only after its end.
    let one = made("builtins:set", &[[&control]]);
    let named = json!({"cancel": false, "bounded": stalled});
    own(lanes, "_settle")
        .call_named::<()>("", [one], named)
        .await?;
    let form = "ws control dispatcher failed peer=%s";
    tell_error(lanes, &control, form, &[SEND_FAILED]).await
}
