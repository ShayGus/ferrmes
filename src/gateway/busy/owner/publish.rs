//! What the owner tells the clients of a chat: the messages that wait, the parts of the running turn, the questions of
//! the agent. The clients see the state of one moment, so the owner reads again when something new came between.

use serde_json::{Value, json};

use super::{bring_back, near_of, open_chat};
use crate::gateway::{
    busy::{Step, add_to, fields, made, session_of},
    commands::step::{is_a, refusal},
    delivery::objects::shown,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Tuple, is_true},
    },
};

const OVERTAKEN: &[&str] = &["gateway.session_events:Overtaken"];
const RETRY: &str = "gateway.session_authority:_schedule_pending_retry.<locals>.retry";
const RETRY_DONE: &str = "gateway.session_authority:_schedule_pending_retry.<locals>._done";
const RETRY_RUN: &str = "gateway.session_authority:_schedule_pending_retry.<locals>._run_tracked";
const RETRY_TELL: &str = "gateway.session_authority:_schedule_pending_retry.<locals>._tell";
const RETRY_WORK: &str = "gateway.session_authority:_schedule_pending_retry.<locals>._worker";
const RETRY_ARM: &str = "gateway.session_authority:_schedule_pending_retry.<locals>._arm_timer";
const CHECK: &str = "gateway.session_authority:with_running_generation.<locals>.check";
const APPLY: &str = "gateway.session_authority:with_running_generation.<locals>.apply";
const ANSWER: &str = "gateway.session_authority:respond.<locals>.answer";
const ANSWER_NOW: &str = "gateway.session_authority:respond.<locals>.<lambda>";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority._publish_pending",
        |call| async {
            let near = Live::argument(call, "ref");
            publish(&Live::argument(call, "self"), &near).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._schedule_pending_retry",
        |call, include_local_info: Value| async {
            try_again(call, is_true(&include_local_info)).await
        }
    ),
    inner!(RETRY_ARM, |call| async {
        let work = async {
            let (owner, live) = (Live::argument(call, "self"), Live::argument(call, "live"));
            if !is_still(&owner, &live, call).await? {
                return forget_retry(&live).await;
            }
            let known = json!({
                "self": owner, "live": live, "ref": owner.given("ref"), "loop": owner.given("loop"),
            });
            let retry = owner.callback(RETRY, known, &[]).await?;
            let timer = Live::argument(call, "loop")
                .part_of("call_later", (0.05, retry))
                .await?;
            live.set("pending_retry_timer", timer).await
        };
        Live::argument(call, "live")
            .hold("event_stream.lock", work)
            .await
    }),
    inner!(RETRY, |call| async { start_retry(call).await }),
    flow!(RETRY_RUN, |call| async { retry_in_thread(call).await }),
    inner!(RETRY_WORK, |call| async {
        let done = retry_now(call).await;
        let main = Live::argument(call, "loop");
        if !main.call::<bool>("is_closed", ()).await? {
            let known = json!({"done": main.given("done"), "error": done.err()});
            let tell = main.callback(RETRY_TELL, known, &[]).await?;
            main.call::<Value>("call_soon_threadsafe", [tell]).await?;
        }
        Ok(())
    }),
    inner!(RETRY_TELL, |call| async {
        let done = Live::argument(call, "done");
        if done.call("done", ()).await? {
            return Ok(());
        }
        match Live::optional(call, "error") {
            Some(error) => done.call("set_exception", [error]).await,
            None => done.call("set_result", [Value::Null]).await,
        }
    }),
    inner!(RETRY_DONE, |call| async { end_retry(call).await }),
    flow!(
        "gateway.session_authority:SessionAuthority.publish_execution",
        |call, session_id: Value, generation: Value, event_type: Value| async {
            publish_part(call, &session_id, &generation, &event_type).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.register_approval",
        |call| async {
            let owner = Live::argument(call, "self");
            let open = owner.other("gateway.session_prompt_restore:open_approval");
            let known = (
                &owner,
                owner.given("session_id"),
                owner.given("generation"),
                owner.given("route"),
                owner.given("data"),
            );
            let named = json!({"timeout_s": owner.given("timeout_s")});
            open.call_named::<Value>("", known, named).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.register_clarify",
        |call| async {
            let owner = Live::argument(call, "self");
            let open = owner.other("gateway.session_prompt_restore:open_clarify");
            let known = (
                &owner,
                owner.given("session_id"),
                owner.given("generation"),
                owner.given("entry"),
            );
            let named = json!({"timeout_s": owner.given("timeout_s")});
            open.call_named::<Value>("", known, named).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.respond",
        |call, kind: Value| async { respond(call, &kind).await }
    ),
    inner!(ANSWER, |call, prompt_id: Value| async {
        let (owner, live) = (Live::argument(call, "self"), Live::argument(call, "live"));
        looks(&live, &Live::argument(call, "actor")).await?;
        if prompt_id.as_str().is_none_or(str::is_empty) {
            return Err(refusal("invalid_params"));
        }
        let known = (
            owner.given("session_id"),
            owner.given("generation"),
            prompt_id,
            owner.given("response"),
        );
        let named = json!({"kind": owner.given("kind")});
        live.make_named("controls.respond", known, named).await
    }),
    flow!(ANSWER_NOW, |call| async {
        let owner = Live::argument(call, "self");
        let known = json!({
            "self": owner, "live": owner.given("live"), "actor": owner.given("actor"),
            "session_id": owner.given("session_id"), "generation": owner.given("generation"),
            "prompt_id": owner.given("prompt_id"), "response": owner.given("response"),
            "kind": owner.given("kind"),
        });
        let answer = owner.callback(ANSWER, known, &[]).await?;
        let known = (owner.given("session_id"), owner.given("generation"), answer);
        owner.make("with_running_generation_async", known).await
    }),
    flow!(
        "gateway.session_authority:SessionAuthority.check_approval_generation",
        |call, session_id: Value, generation: Value| async {
            let owner = Live::argument(call, "self");
            let near = near_of(&owner, &session_id).await?;
            let handle = owner.part_of("_handle", [near]).await?;
            let (turn, state): (Value, Value) =
                fields(&handle, &["execution_generation", "execution_state"]).await?;
            if turn != generation || state != "running" {
                return Err(refusal("stale_generation"));
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.with_running_generation",
        |call| async { in_turn(call, "read_then_lock").await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.with_running_generation_async",
        |call| async { in_turn(call, "read_then_lock_async").await }
    ),
    inner!(CHECK, |call| async {
        let owner = Live::argument(call, "self");
        let known = (owner.given("session_id"), owner.given("generation"));
        owner.make("check_approval_generation", known).await
    }),
    inner!(APPLY, |call| async {
        Live::argument(call, "apply").make("", ()).await
    }),
    flow!(
        "gateway.session_authority:SessionAuthority._settle_cancelled",
        |call, admission_id: Value, outcome: Value| async {
            settle_cancelled(call, &admission_id, outcome).await
        }
    ),
];

async fn reads(any: &Live<'_>) -> Step<usize> {
    let count = any.other("gateway.session_authority:READ_THEN_LOCK_READS");
    count.call("__int__", ()).await
}

/// Tells the clients which messages wait. The state comes from the database without a lock. A number gives the order,
/// so an old state never comes after a newer one.
async fn publish(owner: &Live<'_>, near: &Live<'_>) -> Step<()> {
    let session = session_of(near).await?;
    bring_back(owner, &session).await?;
    let live = open_chat(owner, &session).await?;
    let events = live.part("event_stream").await?;
    let number = async {
        add_to(&live, "pending_ticket").await?;
        live.field::<i64>("pending_ticket").await
    };
    let number = live.hold("event_stream.lock", number).await?;
    let mut is_done = false;
    for _ in 0..reads(owner).await? {
        let mark: Value = events.call("durable_watermark", ()).await?;
        let handle = owner.part_of("_handle", [near]).await?;
        let rows = "gateway.session_queued_controls:pending_rows";
        let rows = owner.other(rows).part_of("", (owner, near)).await?;
        let mut pending = Vec::new();
        for row in rows.items().await? {
            let receipt = owner.part_of("_pending_receipt", [row]).await?;
            pending.push(
                owner
                    .other("dataclasses:asdict")
                    .part_of("", [receipt])
                    .await?,
            );
        }
        let work = async {
            if live.field::<i64>("pending_published").await? > number {
                return Ok(true);
            }
            if events.call::<Value>("durable_watermark", ()).await? != mark {
                return Ok(false);
            }
            live.set("pending_published", number).await?;
            let now = ["execution_state", "execution_generation", "revision"];
            let (state, turn, revision): (Value, Value, Value) = fields(&handle, &now).await?;
            let held = "gateway.session_queue_hold:queue_held";
            let held: Value = owner.function(held, (&live, &pending)).await?;
            let protocol = owner.other("gateway.session_authority:CANONICAL_GATEWAY_PROTOCOL");
            let state = json!({
                "stored_session_id": session, "pending": pending,
                "authority_epoch": owner.field::<Value>("epoch").await?, "queue_held": held,
                "desktop_protocol": protocol, "running": state == "running",
                "execution_generation": turn, "revision": revision,
            });
            let named = json!({"event_type": "session.info"});
            events
                .call_named::<Value>("publish", (&session, state), named)
                .await?;
            Ok(true)
        };
        is_done = live.hold("event_stream.lock", work).await?;
        if is_done {
            break;
        }
    }
    if !is_done {
        owner
            .call::<Value>("_schedule_pending_retry", (&live, near))
            .await?;
    }
    let wake = "gateway.session_bot_mailbox:wake_bot_receipts";
    owner
        .function::<Value>(wake, (owner, session))
        .await
        .map(drop)
}

async fn is_stopping(owner: &Live<'_>) -> Step<bool> {
    owner.is_on("_stopping").await
}

/// Whether the gateway runs, and the chat still has this state object.
async fn is_still(owner: &Live<'_>, live: &Live<'_>, call: &Call) -> Step<bool> {
    let session = session_of(&Live::argument(call, "ref")).await?;
    if is_stopping(owner).await? {
        return Ok(false);
    }
    match owner.make("sessions.get", [session]).await? {
        Some(now) => now.same(live).await,
        None => Ok(false),
    }
}

async fn forget_retry(live: &Live<'_>) -> Step<()> {
    for name in ["scheduled", "dirty", "pending", "local_info"] {
        live.set(&format!("pending_retry_{name}"), false).await?;
    }
    Ok(())
}

/// Each read of the state was too old, so the owner tries again a moment later. All these requests make one new try.
async fn try_again(call: &Call, is_info: bool) -> Step<()> {
    let owner = Live::argument(call, "self");
    let (live, near) = (Live::argument(call, "live"), Live::argument(call, "ref"));
    let session = shown(&session_of(&near).await?);
    let count = reads(&owner).await?;
    tracing::warn!(
        "Snapshot publish for {session} overtaken {count} times; scheduling fresh publish"
    );
    let running = owner.other("asyncio:get_running_loop").make("", ()).await;
    let main = match running {
        Err(error) if error.is("builtins:RuntimeError") => owner.child("_loop").await?,
        running => running?,
    };
    let Some(main) = main else {
        return Ok(());
    };
    if main.call("is_closed", ()).await? || is_stopping(&owner).await? {
        return Ok(());
    }
    let work = async {
        if is_stopping(&owner).await? {
            return Ok(false);
        }
        let what = if is_info { "local_info" } else { "pending" };
        live.set(&format!("pending_retry_{what}"), true).await?;
        if live.is_on("pending_retry_scheduled").await?
            || !is_same(&live, "pending_retry_task", &Value::Null).await?
        {
            live.set("pending_retry_dirty", true).await?;
            return Ok(false);
        }
        live.set("pending_retry_scheduled", true).await?;
        Ok(true)
    };
    if !live.hold("event_stream.lock", work).await? {
        return Ok(());
    }
    let known = json!({"self": owner, "live": live, "ref": near, "loop": main});
    let arm = owner.callback(RETRY_ARM, known, &[]).await?;
    match main.call::<Value>("call_soon_threadsafe", [arm]).await {
        Err(error) if error.is("builtins:RuntimeError") => {
            live.hold("event_stream.lock", forget_retry(&live)).await
        }
        done => done.map(drop),
    }
}

/// The time for the new try came. It reads the database, so it runs in a thread that the stop of the gateway knows.
async fn start_retry(call: &Call) -> Step<()> {
    let (owner, live) = (Live::argument(call, "self"), Live::argument(call, "live"));
    let near = Live::argument(call, "ref");
    let work = async {
        live.set("pending_retry_timer", Value::Null).await?;
        let is_still = is_still(&owner, &live, call).await?;
        let (pending, info): (bool, bool) = fields(
            &live,
            &["pending_retry_pending", "pending_retry_local_info"],
        )
        .await?;
        forget_retry(&live).await?;
        if !is_still {
            return Ok(None);
        }
        let known = json!({
            "self": owner, "live": live, "ref": near, "run_pending": pending, "run_local": info,
            "loop": owner.given("loop"),
        });
        let run = owner.callback(RETRY_RUN, known, &[]).await?;
        let run = match run {
            Some(run) => run.later("", ()).await?,
            None => None,
        };
        let task = owner.other("asyncio:create_task").later("", [run]).await?;
        live.set("pending_retry_task", &task).await?;
        owner
            .call::<()>("_pending_retry_tasks.add", [&task])
            .await?;
        Ok(task)
    };
    if let Some(task) = live.hold("event_stream.lock", work).await? {
        let known = json!({"self": owner, "live": live, "ref": near});
        let done = owner.callback(RETRY_DONE, known, &["done_task"]).await?;
        task.call::<()>("add_done_callback", [done]).await?;
    }
    Ok(())
}

async fn end_retry(call: &Call) -> Step<()> {
    let (owner, live) = (Live::argument(call, "self"), Live::argument(call, "live"));
    let (near, task) = (
        Live::argument(call, "ref"),
        Live::argument(call, "done_task"),
    );
    owner
        .call::<()>("_pending_retry_tasks.discard", [&task])
        .await?;
    let work = async {
        if is_same(&live, "pending_retry_task", &json!(task)).await? {
            live.set("pending_retry_task", Value::Null).await?;
        }
        if !live.is_on("pending_retry_dirty").await? || !is_still(&owner, &live, call).await? {
            return Ok((false, false));
        }
        live.set("pending_retry_dirty", false).await?;
        fields(
            &live,
            &["pending_retry_pending", "pending_retry_local_info"],
        )
        .await
    };
    let (pending, info): (bool, bool) = live.hold("event_stream.lock", work).await?;
    if !task.call::<bool>("cancelled", ()).await?
        && let Some(error) = task.make("exception", ()).await?
    {
        let error: String = owner.function("builtins:repr", [error]).await?;
        let session = shown(&session_of(&near).await?);
        tracing::warn!("Pending snapshot retry failed for {session}: {error}");
    }
    if pending {
        owner
            .call::<Value>("_schedule_pending_retry", (live, near))
            .await?;
    } else if info {
        let named = json!({"include_local_info": true});
        owner
            .call_named::<Value>("_schedule_pending_retry", (live, near), named)
            .await?;
    }
    Ok(())
}

/// Whether a field that can hold a task holds exactly this one. To read a task as a value would wait for it.
async fn is_same(of: &Live<'_>, name: &str, task: &Value) -> Step<bool> {
    let own = made("builtins:getattr", &(of, name));
    of.function("operator:is_", (own, task)).await
}

/// Runs the new try in a thread that the stop of the gateway waits for.
async fn retry_in_thread(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "self");
    let main = Live::argument(call, "loop");
    let near = Live::argument(call, "ref");
    let done = main.later("create_future", ()).await?;
    let known = json!({
        "self": owner, "live": owner.given("live"), "ref": near, "loop": main, "done": done,
        "run_pending": owner.given("run_pending"), "run_local": owner.given("run_local"),
    });
    let work = owner.callback(RETRY_WORK, known, &[]).await?;
    let session: String = shown(&session_of(&near).await?).chars().take(12).collect();
    let context = owner
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let named = json!({
        "target": context.part("run").await?, "args": Tuple { items: [work] },
        "name": format!("pending-retry-{session}"), "daemon": true,
    });
    let thread = owner
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    let track = "gateway.session_runtime_workers:track_owner_thread";
    owner.function::<Value>(track, (&owner, &thread)).await?;
    if let Err(error) = thread.call::<()>("start", ()).await {
        let untrack = "gateway.session_runtime_workers:untrack_owner_thread";
        owner.function::<Value>(untrack, (&owner, thread)).await?;
        return Err(error);
    }
    owner
        .function::<Value>("asyncio:wait_for", (done, Value::Null))
        .await
        .map(drop)
}

/// The new try itself.
async fn retry_now(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "self");
    let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
    if call.get("run_pending").unwrap_or(false) {
        owner.call::<Value>("_publish_pending", [&near]).await?;
    }
    if call.get("run_local").unwrap_or(false) {
        let publish = owner.other("gateway.session_local:publish_local_session_info");
        publish
            .call_named::<Value>("", (&owner, near), json!({"live": live}))
            .await?;
    }
    Ok(())
}

/// One part of a running turn, such as some words of the answer. A part that comes after the end of the turn is lost.
async fn publish_part(call: &Call, session: &Value, turn: &Value, kind: &Value) -> Step<bool> {
    let owner = Live::argument(call, "self");
    let Some(live) = owner.make("sessions.get", [session]).await? else {
        // The chat is closed, so nobody sees it. An error here would stop the background work that sends it.
        return Ok(false);
    };
    let events = live.part("event_stream").await?;
    let work = async {
        if owner.call::<Value>("executing.get", [session]).await? != *turn {
            return Ok(false);
        }
        let mut part = Live::argument(call, "payload");
        if let Some(place) = events.child("turn_segments").await?
            && place.value::<Value>(0).await? == *turn
        {
            // Each part has its place in the answer.
            let place = place.part_of("__getitem__", [1]).await?;
            let stamp = "tui_gateway.stream_segments:stamp_reply_frame";
            part = owner.other(stamp).part_of("", (place, kind, part)).await?;
        }
        events
            .call::<Value>("note_progress", (turn, kind, &part))
            .await?;
        let named = json!({"event_type": kind});
        let sent: Value = events
            .call_named("publish", (session, &part), named)
            .await?;
        let api = "gateway.session_api_turn:publish_api_event";
        let seen: Value = owner.function(api, (&owner, session, kind, part)).await?;
        Ok(is_true(&sent) || is_true(&seen))
    };
    live.hold("event_stream.lock", work).await
}

/// Refuses a client that does not look at the chat.
async fn looks(live: &Live<'_>, actor: &Live<'_>) -> Step<()> {
    let near = live.part_of("subscribers.values", ()).await?;
    if live.function("operator:contains", (near, actor)).await? {
        return Ok(());
    }
    let why = refusal("permission_denied").with("field", "subscription");
    Err(why.with("detail", "resume required"))
}

/// The answer of a person to a question of the agent.
async fn respond<'a>(call: &'a Call, kind: &Value) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "self");
    let (actor, near) = (Live::argument(call, "actor"), Live::argument(call, "ref"));
    let right = match kind.as_str() {
        Some("approval") => "session:approve",
        Some("clarify") => "session:respond",
        _ => return Err(refusal("invalid_params")),
    };
    owner
        .call::<()>("authorize", (&actor, &near, right))
        .await?;
    let session = session_of(&near).await?;
    let live = open_chat(&owner, &session).await?;
    let turn: Value = call.get("generation").unwrap_or_default();
    let work = async {
        looks(&live, &actor).await?;
        if turn.is_i64() || turn.is_u64() {
            Ok(())
        } else {
            Err(refusal("stale_generation"))
        }
    };
    live.hold("event_stream.lock", work).await?;
    let (question, response) = (owner.given("prompt_id"), owner.given("response"));
    let known = json!({
        "self": owner, "live": live, "actor": actor, "session_id": session, "generation": turn,
        "prompt_id": question, "response": response, "kind": kind,
    });
    let answer = owner.callback(ANSWER_NOW, known, &[]).await?;
    let gate = "gateway.session_prompt_restore:gate_answer";
    let known = (&owner, actor, near, turn, question, response, kind, answer);
    owner.made_by(gate, known).await
}

/// Does something while exactly this turn runs. The database is asked only when the memory does not know the turn.
async fn in_turn<'a>(call: &'a Call, way: &str) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "self");
    let (session, turn): (Value, Value) = (
        call.get("session_id").unwrap_or_default(),
        call.get("generation").unwrap_or_default(),
    );
    let apply = Live::argument(call, "apply");
    let live = open_chat(&owner, &session).await?;
    let work = async {
        if owner.call::<Value>("executing.get", [&session]).await? == turn {
            return Ok((true, apply.make("", ()).await?));
        }
        Ok((false, None))
    };
    let (is_done, result) = live.hold("event_stream.lock", work).await?;
    if is_done {
        return Ok(result);
    }
    let known = json!({"self": owner, "session_id": session, "generation": turn});
    let check = owner.callback(CHECK, known, &[]).await?;
    let apply = owner
        .callback(APPLY, json!({"apply": apply}), &["checked"])
        .await?;
    match live
        .part("event_stream")
        .await?
        .make(way, (check, apply))
        .await
    {
        Err(error) if is_a(&owner, &error, OVERTAKEN).await? => Err(refusal("storage_unavailable")),
        done => done,
    }
}

/// The end of a message that never ran. Each one that waits for it gets its end, or it would wait for ever.
async fn settle_cancelled(call: &Call, id: &Value, outcome: Value) -> Step<()> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let session = session_of(&near).await?;
    bring_back(&owner, &session).await?;
    let live = open_chat(&owner, &session).await?;
    owner.call::<Value>("_publish_pending", [&near]).await?;
    let epoch: Value = owner.field("epoch").await?;
    let work = async {
        // The end must not look like the end of the turn that runs before it.
        let running = live.part("event_stream.execution").await?;
        let own = json!({"authority_epoch": epoch, "admission_id": id});
        live.set("event_stream.execution", own).await?;
        let end = json!({"text": "", "content": "", "admission_id": id, "outcome": outcome});
        let sent = live
            .call::<Value>("event_stream.publish", (&session, end))
            .await;
        live.set("event_stream.execution", running).await?;
        sent
    };
    live.hold("event_stream.lock", work).await?;
    owner.call::<()>("cancel_obligations.discard", [id]).await?;
    owner.call::<()>("native_waiters.discard", [id]).await?;
    owner.call::<Value>("take_admission_raw", [id]).await?;
    let drop_turn = "gateway.session_authority:drop_producer_turn";
    owner.function::<Value>(drop_turn, (&owner, id)).await?;
    if let Some(waiter) = owner.later("waiters.pop", (id, Value::Null)).await?
        && !waiter.call::<bool>("done", ()).await?
    {
        waiter.call::<()>("set_result", [Value::Null]).await?;
    }
    owner.call::<Value>("_schedule", [near]).await?;
    let count = "gateway.session_authority:busy_row_settled";
    owner
        .function::<Value>(count, (id, outcome))
        .await
        .map(drop)
}
