//! A message that comes while the chat has a turn, from an app that reads its messages one after the other. The app goes
//! on when the queue has the message, and another task sends the answer.

use serde_json::{Value, json};

use super::{
    marker::{hand_back_choice, move_marker},
    own, reset, set,
};
use crate::gateway::{
    busy::{NONE, Step},
    commands::step::except,
    delivery::objects::shown,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Set,
    },
};

const OBSERVE: &str = "gateway.session_ingress:dispatch_shared_busy.<locals>.observe";
const SETTLE: &str = "gateway.session_ingress:_hold_until_committed.<locals>.settle";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress:dispatch_shared_busy",
        |call| async { dispatch(call).await }
    ),
    flow!(OBSERVE, |call| async { observe(call).await }),
    flow!(
        "gateway.session_ingress:_hold_until_committed",
        |call| async {
            // The next command of the app waits for this message.
            let app = Live::argument(call, "adapter");
            let now = own(&app, "asyncio.get_running_loop")
                .part_of("", ())
                .await?;
            let settled = part(now.later("create_future", ()).await?)?;
            let known = json!({"settled": settled});
            let settle = app.callback(SETTLE, known, &["_"]).await?;
            for name in ["committed", "task"] {
                app.given(name)
                    .call::<()>("add_done_callback", [&settle])
                    .await?;
            }
            let none = app.other("builtins:set").part_of("", NONE).await?;
            let held = app
                .part_of("__dict__.setdefault", ("_uncommitted_inputs", none))
                .await?;
            held.call::<()>("add", [&settled]).await?;
            let forget = held.part("discard").await?;
            settled.call::<()>("add_done_callback", [forget]).await
        }
    ),
    inner!(SETTLE, |call| async {
        let settled = Live::argument(call, "settled");
        if !settled.call::<bool>("done", ()).await? {
            settled.call::<()>("set_result", [Value::Null]).await?;
        }
        Ok(())
    }),
];

fn part(object: Option<Live<'_>>) -> Step<Live<'_>> {
    object.ok_or_else(|| HermesError::new("builtins:RuntimeError", "there is no event loop"))
}

async fn dispatch(call: &Call) -> Step<()> {
    let app = Live::argument(call, "adapter");
    let event = Live::argument(call, "event");
    let is_safe: bool = app
        .function("builtins:bool", [app.given("durable")])
        .await?;
    for name in ["_producer_delivery", "_busy_observed"] {
        event.set(name, true).await?;
    }
    let source = own(&app, "replace_source")
        .part_of("", [event.child("source").await?])
        .await?;
    let copy = own(&app, "replace");
    let copy = copy
        .part_of_named("", [&event], json!({"source": source}))
        .await?;
    let now = own(&app, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let accepted = part(now.later("create_future", ()).await?)?;
    let committed = part(now.later("create_future", ()).await?)?;
    let known = json!({
        "adapter": app, "event": event, "session_key": app.given("session_key"), "delivery_event": copy,
        "accepted": accepted,
    });
    let observe = app.callback(OBSERVE, known, &[]).await?;
    let token = set(&app, "busy_acceptance", &accepted).await?;
    let commit_token = set(&app, "busy_commit", &committed).await?;
    let work = async {
        // The task sends the answer to the place that this message came from.
        copy.set("_admission_raw", event.child("raw_message").await?)
            .await?;
        let turn = own(&app, "_adapter_turn")
            .part_of("", (&app, &copy))
            .await?;
        let work = async {
            let work = part(observe)?.later("", ()).await?;
            part(own(&app, "asyncio.create_task").later("", [work]).await?)
        };
        turn.hold("", work).await
    };
    let task = work.await;
    reset(&app, "busy_acceptance", token).await?;
    reset(&app, "busy_commit", commit_token).await?;
    let task = task?;
    app.call::<()>("_background_tasks.add", [&task]).await?;
    let forget = app.part("_background_tasks.discard").await?;
    task.call::<()>("add_done_callback", [forget]).await?;
    let work = async {
        first_of(&app, &accepted, &task).await?;
        if is_safe && !task.call::<bool>("done", ()).await? {
            first_of(&app, &committed, &task).await?;
        }
        Ok(())
    };
    let done: Step<()> = work.await;
    if let Err(error) = done {
        if error.is_cancel() && !accepted.call::<bool>("done", ()).await? {
            task.call::<Value>("cancel", ()).await?;
        }
        return Err(error);
    }
    if task.call("done", ()).await? {
        task.make("result", ()).await?;
    } else if !committed.call::<bool>("done", ()).await? {
        own(&app, "_hold_until_committed")
            .call::<Value>("", (&app, committed, task))
            .await?;
    }
    Ok(())
}

/// Waits for the first of the two.
async fn first_of(app: &Live<'_>, one: &Live<'_>, task: &Live<'_>) -> Step<()> {
    let both = Set {
        items: vec![one, task],
        is_frozen: false,
    };
    let named = json!({"return_when": own(app, "asyncio.FIRST_COMPLETED")});
    own(app, "asyncio.wait")
        .make_named("", [both], named)
        .await
        .map(drop)
}

/// The task that waits for the answer and sends it.
async fn observe(call: &Call) -> Step<()> {
    let app = Live::argument(call, "adapter");
    let (event, copy) = (
        Live::argument(call, "event"),
        Live::argument(call, "delivery_event"),
    );
    let route = app.given("session_key");
    let has_gateway = app.child("gateway_runner").await?.is_some();
    event.set("_turn_marker_handoff", has_gateway).await?;
    let work = async {
        let response = app.make("_message_handler", [&event]).await?;
        move_marker(&event, &copy).await?;
        let keeps: Value = event.field("_turn_marker_handoff").await?;
        copy.set("_turn_marker_handoff", keeps).await?;
        hand_back_choice(&event, &copy).await?;
        own(&app, "deliver_response")
            .make("", (&app, &copy, &route, response))
            .await
    };
    let mut result = Ok(());
    let mut sent = Some(json!(false));
    match except(work.await) {
        Ok(Ok(answer)) => sent = answer.map(|answer| json!(answer)),
        Ok(Err(error)) => {
            if Live::argument(call, "accepted").call("done", ()).await? {
                let name = shown(&app.field("name").await?);
                tracing::error!("[{name}] Queued busy follow-up failed: {}", error.text());
                result = app
                    .call::<Value>("_notify_turn_error", (&copy, error))
                    .await
                    .map(drop);
            } else {
                // The queue does not have it. The app gets the error as before.
                result = Err(error);
            }
        }
        Err(cancel) => result = Err(cancel),
    }
    own(&app, "settle_busy_arrival")
        .call::<Value>("", [&event])
        .await?;
    own(&app, "close_observed_turn")
        .call::<Value>("", (&event, sent))
        .await?;
    app.call::<Value>("_release_turn_marker", [&copy]).await?;
    app.call::<Value>("_release_turn_marker", [&event]).await?;
    own(&app, "_run_own_post_delivery")
        .call::<Value>("", (&app, route, event))
        .await?;
    result
}
