//! The list of results from helper agents, and who sends each one. It is all of `gateway/run_notifications_ledger.py`
//! of Hermes.
//!
//! Each step with the database runs in a thread of Python, because it can wait for a long time. Before the gateway
//! sends a result, it claims it. When the gateway stops in the middle, it gives the claim back.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Result, caught, objects::shown, values::is_true};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{AnyText, Dict, Object, Tuple},
};

const MODULE: &str = "gateway.run_notifications_ledger";
const POOL: &str = "gateway.run_notifications_ledger:_POOL";
const CHANGED: &str = "gateway.run_notifications_ledger:_inflight_changed";
const PATIENCE: &str = "gateway.run_notifications_ledger:CANCEL_LAND_TIMEOUT_S";

const SETTLE_ALL: &str = "gateway.run_notifications_ledger:settle_claims.<locals>.<lambda>";
const CLAIM: &str = "gateway.run_notifications_ledger:claim.<locals>.<lambda>";
const CLAIM_EVENT: &str =
    "gateway.run_notifications_ledger:claim_async_delegation_siblings.<locals>.<lambda>";
const GIVE_BACK: &str = "gateway.run_notifications_ledger:_LateClaim.give_up.<locals>.<lambda>";
const FINISHED: &str = "gateway.run_notifications_ledger:start_async_delivery.<locals>.finished";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_notifications_ledger:_op_done",
        &[],
        |call| async { count(&Live::name(call, CHANGED), -1).await }
    ),
    flow!(
        "gateway.run_notifications_ledger:_submit_op",
        &[],
        |call| async { submit(&Live::argument(call, "fn"), &Live::argument(call, "pool")).await }
    ),
    flow!(
        "gateway.run_notifications_ledger:_submit",
        &[],
        |call| async {
            let work = Live::argument(call, "fn");
            start(&work).await
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:quiesce",
        &[],
        |call, timeout: f64| async {
            let changed = Live::name(call, CHANGED);
            let end = Duration::try_from_secs_f64(timeout.max(0.0)).ok();
            let end = end.and_then(|time| Instant::now().checked_add(time));
            let wait = async {
                loop {
                    let left = running(&changed).await?;
                    let rest = end.map(|end| end.saturating_duration_since(Instant::now()));
                    if left == 0 || rest.is_some_and(|rest| rest.is_zero()) {
                        return Ok(left);
                    }
                    let rest = json!({"timeout": rest.map(|rest| rest.as_secs_f64())});
                    changed.call_named::<Value>("wait", (), rest).await?;
                }
            };
            changed.hold("", wait).await
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:_landed",
        &[PATIENCE],
        |call| async { wait_a_little(call, &Live::argument(call, "future")).await }
    ),
    flow!(
        "gateway.run_notifications_ledger:settle_claims",
        &[PATIENCE],
        |call| async {
            let ops = Live::argument(call, "ops").items().await?;
            settle_all(call, &Live::argument(call, "settle"), ops).await
        }
    ),
    inner!(SETTLE_ALL, &[], |call| async {
        let settle = Live::argument(call, "settle");
        for op in Live::argument(call, "ops").items().await? {
            let op: Tuple<Vec<Value>> = op.field("").await?;
            settle.call::<Value>("", op.items).await?;
        }
        Ok(())
    }),
    flow!(
        "gateway.run_notifications_ledger:claim",
        &[],
        |call, delegation_id: Value| async {
            let work = Live::argument(call, "fn");
            claim(&Live::argument(call, "settle"), &work, &delegation_id).await
        }
    ),
    inner!(CLAIM, &[], |call| async {
        let id: Value = Live::argument(call, "fn").call("", ()).await?;
        let late = Live::argument(call, "late");
        late.call::<Value>("landed", [id]).await
    }),
    flow!(
        "gateway.run_notifications_ledger:_LateClaim.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_settle", Object::argument("settle")).await?;
            this.set("_delegation_id", Object::argument("delegation_id"))
                .await?;
            let lock = this.made_by("gateway.run_notifications_ledger:threading.Lock", ());
            this.set("_lock", lock.await?).await?;
            this.set("_claim_id", Value::Null).await?;
            for name in ["_landed", "_gave_up", "_deferred"] {
                this.set(name, false).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:_LateClaim.landed",
        &[],
        |call, claim_id: Value| async {
            let this = Live::argument(call, "self");
            let note = async {
                this.set("_claim_id", &claim_id).await?;
                this.set("_landed", true).await?;
                is_mine(&this).await
            };
            if this.hold("_lock", note).await? {
                give_back(&this).await?;
            }
            Ok(claim_id)
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:_LateClaim.give_up",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let note = async {
                this.set("_gave_up", true).await?;
                is_mine(&this).await
            };
            if this.hold("_lock", note).await?
                && let Some(work) = this.callback(GIVE_BACK, json!({"self": this}), &[]).await?
            {
                submit(&work, &this.other(POOL)).await?;
            }
            Ok(())
        }
    ),
    inner!(GIVE_BACK, &[], |call| async {
        give_back(&Live::argument(call, "self")).await
    }),
    flow!(
        "gateway.run_notifications_ledger:_LateClaim._take",
        &[],
        |call| async { is_mine(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_notifications_ledger:claim_async_delegation_siblings",
        &[PATIENCE],
        |call| async { Box::pin(claim_group(call)).await }
    ),
    inner!(CLAIM_EVENT, &[], |call, owner: String| async {
        let claim = Live::name(call, "agent.subagents.background:claim_event_delivery");
        claim
            .call::<Value>("", (Live::argument(call, "evt"), owner))
            .await
    }),
    flow!(
        "gateway.run_notifications_ledger:run_orphan_sweep",
        &[],
        |call| async {
            let runner = Live::argument(call, "runner");
            let sweep = async {
                let work = runner.part("_sweep_orphaned_completion_ledgers").await?;
                let pool = runner.other("gateway.run_notifications_ledger:_SWEEP_POOL");
                let work = submit(&work, &pool).await?;
                asyncio(&runner).call::<Value>("wrap_future", [work]).await
            };
            let swept = sweep.await;
            // The time until the next one starts at the end of this one.
            let now: Value = Live::argument(call, "monotonic").call("", ()).await?;
            runner.set("_orphan_sweep_finished_at", now).await?;
            swept.map(drop)
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:start_async_delivery",
        &[],
        |call| async {
            let runner = Live::argument(call, "runner");
            let events = Live::argument(call, "async_events");
            // A look at the list between now and the start of the task must see these results.
            runner.set("_async_notices_in_delivery", &events).await?;
            let batch = runner.made_by("builtins:list", [&events]).await?;
            let work = "gateway.run_notifications_ledger:deliver_async_events";
            let (processes, clock) = ("_pr", "monotonic");
            let args = (
                &runner,
                &events,
                Live::argument(call, processes),
                Live::argument(call, clock),
            );
            let work = runner.made_by(work, args).await?;
            let task = asyncio(&runner).part_of("create_task", [work]).await?;
            let known = json!({"async_events": events, "batch": batch});
            let finished = runner.callback(FINISHED, known, &["_task"]).await?;
            task.call::<Value>("add_done_callback", [finished]).await?;
            Ok(task)
        }
    ),
    inner!(FINISHED, &[], |call| async {
        Live::argument(call, "async_events")
            .call::<Value>("clear", ())
            .await?;
        let release = Live::name(call, "agent.completion_notices.awaiting:release");
        release
            .call::<Value>("", [Live::argument(call, "batch")])
            .await
    }),
    flow!(
        "gateway.run_notifications_ledger:deliver_async_events",
        &[],
        |call| async {
            if let Err(error) = caught(Box::pin(deliver(call)).await)? {
                tracing::debug!("Async delegation delivery error: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications_ledger:deliver_async_delegation_groups",
        &[],
        |call| async {
            let mut groups = Vec::new();
            let all = Live::argument(call, "groups").part_of("values", ()).await?;
            for group in all.items().await? {
                groups.push(group.items().await?);
            }
            deliver_groups(call, groups).await
        }
    ),
];

fn asyncio<'a>(any: &Live<'a>) -> Live<'a> {
    any.other("gateway.run_notifications_ledger:asyncio")
}

/// How many steps with the database run now.
async fn running(any: &Live<'_>) -> Result<i64> {
    let running = "gateway.run_notifications_ledger:_inflight";
    any.other(running).field("").await
}

async fn count(changed: &Live<'_>, change: i64) -> Result<()> {
    let work = async {
        let module = changed.other("sys:modules");
        let module = module.part_of("__getitem__", [MODULE]).await?;
        module
            .set("_inflight", running(changed).await? + change)
            .await?;
        if change < 0 {
            changed.call::<Value>("notify_all", ()).await?;
        }
        Ok(())
    };
    changed.hold("", work).await
}

/// Runs the work in a thread of the pool. It counts until it is done, also when somebody cancels it before.
async fn submit<'a>(work: &Live<'a>, pool: &Live<'a>) -> Result<Live<'a>> {
    let changed = work.other(CHANGED);
    count(&changed, 1).await?;
    match pool.part_of("submit", [work]).await {
        Ok(future) => {
            let done = work.other("gateway.run_notifications_ledger:_op_done");
            future.call::<Value>("add_done_callback", [done]).await?;
            Ok(future)
        }
        Err(error) => {
            count(&changed, -1).await?;
            Err(error)
        }
    }
}

/// Runs the work in a thread, with a result that `async` code can wait for.
async fn start<'a>(work: &Live<'a>) -> Result<Option<Live<'a>>> {
    let future = submit(work, &work.other(POOL)).await?;
    asyncio(work).later("wrap_future", [future]).await
}

/// Waits for work that goes on after a cancel, but not for a long time.
async fn wait_a_little(call: &Call, future: &Live<'_>) -> Result<()> {
    let patience: f64 = call.need(PATIENCE).unwrap_or_default();
    let asyncio = asyncio(future);
    let wait = async {
        let future = asyncio.later("shield", [future]).await?;
        asyncio.call::<Value>("wait_for", (future, patience)).await
    };
    match caught(wait.await)? {
        Err(error) if error.is("builtins:TimeoutError") => tracing::warn!(
            "Ledger settle still running {patience:.0}s after its caller was cancelled; not waiting for it"
        ),
        Err(_) => tracing::debug!("Ledger settle failed after its caller was cancelled"),
        Ok(_) => {}
    }
    Ok(())
}

/// Ends all these claims in one step. Each one has its kind, the name of the result and the name of the claim.
async fn settle_all(call: &Call, settle: &Live<'_>, ops: Vec<Live<'_>>) -> Result<()> {
    let mut known = Vec::new();
    for op in ops {
        if is_true(&op.value(2).await?) {
            known.push(op);
        }
    }
    if known.is_empty() {
        return Ok(());
    }
    let known = json!({"settle": settle, "ops": known});
    let Some(work) = settle.callback(SETTLE_ALL, known, &[]).await? else {
        return Ok(());
    };
    let Some(future) = start(&work).await? else {
        return Ok(());
    };
    let asyncio = asyncio(settle);
    if let Some(task) = asyncio.later("current_task", ()).await?
        && task.says("cancelling", ()).await?
    {
        // The caller ends because of a cancel already.
        return wait_a_little(call, &future).await;
    }
    match asyncio.call::<Value>("shield", [&future]).await {
        Err(error) if error.class_name() == "CancelledError" => {
            wait_a_little(call, &future).await?;
            Err(error)
        }
        settled => settled.map(drop),
    }
}

/// Claims one result. After a cancel, the thread that makes the claim gives it back.
async fn claim<'a>(settle: &Live<'a>, work: &Live<'a>, id: &Value) -> Result<Option<Live<'a>>> {
    let late = settle.other("gateway.run_notifications_ledger:_LateClaim");
    let late = late.part_of("", (settle, id)).await?;
    let known = json!({"late": late, "fn": work});
    let Some(work) = settle.callback(CLAIM, known, &[]).await? else {
        return Ok(None);
    };
    let future = start(&work).await?;
    match asyncio(settle).make("shield", [future]).await {
        Err(error) if error.class_name() == "CancelledError" => {
            late.call::<Value>("give_up", ()).await?;
            Err(error)
        }
        claim => claim,
    }
}

/// Whether the caller gives the claim back: it is there, and nobody wants it any more. It says so only one time.
async fn is_mine(late: &Live<'_>) -> Result<bool> {
    let is_it = late.is_on("_landed").await?
        && late.is_on("_gave_up").await?
        && late.is_on("_claim_id").await?
        && !late.is_on("_deferred").await?;
    if is_it {
        late.set("_deferred", true).await?;
    }
    Ok(is_it)
}

async fn give_back(late: &Live<'_>) -> Result<()> {
    let id: Value = late.field("_delegation_id").await?;
    let AnyText(claim) = late.field("_claim_id").await?;
    let settle = late.call::<Value>("_settle", ("defer", id, claim));
    settle.await.map(drop)
}

/// The name of the result in an event.
async fn name_of(event: &Live<'_>) -> Result<String> {
    let id: Value = event.call("get", ["delegation_id"]).await?;
    Ok(if is_true(&id) {
        shown(&id)
    } else {
        String::new()
    })
}

type Claimed<'a> = Tuple<(Live<'a>, Value, String)>;

/// Claims each result of a group that nobody else sends. `None` means that the group must wait: an error of the
/// database gives all claims back.
async fn claim_group(call: &Call) -> Result<Option<Vec<Claimed<'_>>>> {
    let runner = Live::argument(call, "runner");
    let settle = runner.part("_settle_durable_claim").await?;
    let mut claimed = Vec::new();
    let work = async {
        let number: Value = runner.function("builtins:id", [&runner]).await?;
        let owner = format!("gateway-batch:{}", shown(&number));
        for result in Live::argument(call, "deliverable").items().await? {
            let event = result.part_of("__getitem__", [0]).await?;
            let known = json!({"evt": event, "owner": owner});
            let Some(work) = runner.callback(CLAIM_EVENT, known, &[]).await? else {
                continue;
            };
            let id = name_of(&event).await?;
            // Another program can have the result already.
            if let Some(claim) = claim(&settle, &work, &id.into()).await? {
                let items = (event, result.value(1).await?, claim.field("").await?);
                claimed.push(Tuple { items });
            }
        }
        Result::<()>::Ok(())
    };
    let Err(error) = work.await else {
        return Ok(Some(claimed));
    };
    if !error.is_cancel() {
        tracing::warn!("Could not claim an async-completion sibling; deferring the group");
    }
    let mut ops = Vec::new();
    for Tuple {
        items: (event, _, claim),
    } in &claimed
    {
        let op = Tuple {
            items: ("defer", name_of(event).await?, claim),
        };
        ops.extend(settle.made_by("builtins:tuple", [op]).await?);
    }
    settle_all(call, &settle, ops).await?;
    if error.is_cancel() {
        Err(error)
    } else {
        Ok(None)
    }
}

/// Sends the results. Those for the same place go out as one turn.
async fn deliver(call: &Call) -> Result<()> {
    let runner = Live::argument(call, "runner");
    let mut groups: Vec<(Value, Vec<Live<'_>>)> = Vec::new();
    for event in Live::argument(call, "async_events").items().await? {
        runner
            .call::<Value>("_enrich_async_delegation_routing", [&event])
            .await?;
        let fields = runner.part("_ASYNC_GROUP_KEY_FIELDS").await?;
        let place: Value = runner.call("_event_route_key", (&event, fields)).await?;
        match groups.iter_mut().find(|(known, _)| *known == place) {
            Some((_, group)) => group.push(event),
            None => groups.push((place, vec![event])),
        }
    }
    deliver_groups(call, groups.into_iter().map(|(_, group)| group).collect()).await
}

/// Sends each group. A group that the chat refuses goes back into the queue.
async fn deliver_groups(call: &Call, groups: Vec<Vec<Live<'_>>>) -> Result<()> {
    let runner = Live::argument(call, "runner");
    let processes = Live::argument(call, "_pr");
    let sweep = runner.child("_orphan_sweep_task").await?;
    let put_back = async |group: &[Live<'_>]| {
        for event in group {
            processes
                .call::<Value>("completion_queue.put", [event])
                .await?;
        }
        Result::<()>::Ok(())
    };
    for group in groups {
        // While the clean-up of old results uses the database, a new claim would only wait.
        let is_sweeping = match &sweep {
            Some(sweep) => !sweep.says("done", ()).await?,
            None => false,
        };
        if must_wait(call, &group, is_sweeping).await? {
            put_back(&group).await?;
            continue;
        }
        let sent = async {
            let sent: Value = runner
                .call("_deliver_async_delegation_group", [&group])
                .await?;
            if sent == false {
                let pause = "_back_off_refused_completions";
                runner.call::<Value>(pause, [&group]).await?;
                put_back(&group).await?;
            }
            Ok(())
        };
        if let Err(error) = caught(sent.await)? {
            put_back(&group).await?;
            tracing::error!("Async delegation injection error: {}", error.text());
        }
    }
    Ok(())
}

async fn must_wait(call: &Call, group: &[Live<'_>], is_sweeping: bool) -> Result<bool> {
    let events: Vec<Dict> = {
        let mut events = Vec::new();
        for event in group {
            events.push(event.field("").await?);
        }
        events
    };
    if is_sweeping {
        for (event, about) in group.iter().zip(&events) {
            if about.0.get("delegation_id").is_some_and(is_true) {
                let is_part = "agent.subagents.background:is_interim_delegation_event";
                if !event.other(is_part).says("", [event]).await? {
                    return Ok(true);
                }
            }
        }
    }
    for about in &events {
        let next = about.0.get("_watch_next_retry_at").and_then(Value::as_f64);
        let now: f64 = Live::argument(call, "monotonic").call("", ()).await?;
        if next.unwrap_or_default() > now {
            return Ok(true);
        }
    }
    Ok(false)
}
