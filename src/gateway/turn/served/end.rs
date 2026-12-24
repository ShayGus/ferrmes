//! The end of the gateway: no new messages, then the turns end within a time limit, then the clients go.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{super::tools::tell, own, owners, result_of, start};
use crate::gateway::{
    access::ask::{Done, except, is_a, must},
    busy::NONE,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Set},
    },
};

const DESCRIPTOR: &str = "session_runtime_descriptor";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_runtime:wait_gateway_runtime", |call| async {
        let run = Live::argument(call, "runner");
        let end = run.later("wait_for_shutdown", ()).await?;
        let end = run.other("asyncio:create_task").later("", [end]).await?;
        let end = must(end)?;
        let done = Box::pin(wait_for_end(&run, &end)).await;
        if !end.says("done", ()).await? {
            tell(&end, "cancel", ()).await?;
        }
        let wait = run.other("asyncio:gather");
        let named = json!({"return_exceptions": true});
        wait.make_named("", [&end], named).await?;
        done
    }),
    turn!("gateway.run_runtime:_stop_adapters_inbound", |call| async {
        Box::pin(stop_inbound(&Live::argument(call, "runner"))).await
    }),
    turn!("gateway.run_runtime:drain_gateway_runtime", |call| async {
        Box::pin(drain(&Live::argument(call, "runner"))).await
    }),
    turn!(
        "gateway.run_runtime:settle_gateway_runtime",
        |call, budget: Option<f64>, reason: Value| async {
            let run = Live::argument(call, "runner");
            Box::pin(settle(&run, budget, &reason)).await
        }
    ),
];

/// The gateway ends when it wants to. When the way in for the clients ends first, that is an error.
async fn wait_for_end(run: &Live<'_>, end: &Live<'_>) -> Done<()> {
    let clients = run.given("runner.session_api.task");
    let wait = run.other("asyncio:wait");
    let first = json!({"return_when": Object::name("asyncio:FIRST_COMPLETED")});
    wait.make_named("", [both(end, &clients)], first).await?;
    if clients.says("done", ()).await? && !run.is_on("_draining").await? {
        let failed = json!({"state": "failed", "capabilities": NONE});
        tell(run, &format!("{DESCRIPTOR}.update"), [failed]).await?;
        let error = "gateway session API stopped unexpectedly";
        let mut error = HermesError::new("builtins:RuntimeError", error);
        if !clients.says("cancelled", ()).await?
            && let Some(cause) = super::super::plugins::wait::failure(&clients).await?
        {
            error = error.because(&cause);
        }
        return Err(error);
    }
    result_of(end).await.map(drop)
}

fn both<'a>(one: &'a Live<'a>, other: &'a Live<'a>) -> Set<&'a Live<'a>> {
    Set {
        items: vec![one, other],
        is_frozen: false,
    }
}

/// The adapters of all profiles.
async fn adapters<'a>(run: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let mut all = run.part_of("adapters.values", ()).await?.items().await?;
    if let Some(profiles) = run.child("_profile_adapters").await? {
        for group in profiles.part_of("values", ()).await?.items().await? {
            all.extend(group.part_of("values", ()).await?.items().await?);
        }
    }
    Ok(all)
}

async fn stop_inbound(run: &Live<'_>) -> Done<()> {
    let mut tasks = Vec::new();
    for adapter in adapters(run).await? {
        if adapter.child("stop_inbound").await?.is_some() {
            let stop = adapter.later("stop_inbound", ()).await?;
            tasks.push((start(stop).await?, adapter));
        }
    }
    if tasks.is_empty() {
        return Ok(());
    }
    let limit: f64 = own(run, "INBOUND_STOP_SECONDS").field("").await?;
    let wait = run.other("asyncio:wait");
    let all: Vec<_> = tasks.iter().map(|(task, _)| task).collect();
    wait.make_named("", [&all], json!({"timeout": limit}))
        .await?;
    let mut late = Vec::new();
    for (task, adapter) in &tasks {
        let name = str_of(&adapter.field("name").await?);
        if !task.says("done", ()).await? {
            // The adapter stops again when it disconnects.
            tell(task, "cancel", ()).await?;
            tracing::warn!("stop_inbound({name}) missed {limit:.0}s during drain");
            late.push(task);
        } else if !task.says("cancelled", ()).await? && task.make("exception", ()).await?.is_some()
        {
            tracing::warn!("stop_inbound({name}) failed during drain");
        }
    }
    if !late.is_empty() {
        wait.make_named("", [late], json!({"timeout": 1.0})).await?;
    }
    Ok(())
}

async fn drain(run: &Live<'_>) -> Done<()> {
    let Some(descriptor) = run.child(DESCRIPTOR).await? else {
        return Ok(());
    };
    run.set("_draining", true).await?;
    let state = json!({"state": "draining", "capabilities": NONE});
    tell(&descriptor, "update", [state]).await?;
    let reason: Value = descriptor.call("get", ["drain_reason"]).await?;
    let waits = run.other("gateway.drain_control:RESTART_WAIT_REASON");
    if reason == waits.field::<Value>("").await? {
        tell(&descriptor, "__delitem__", ["drain_reason"]).await?;
    }
    let rooms = "gateway.session_hosted_service:stop_hosted_service";
    run.function::<Value>(rooms, [run]).await?;
    // The apps stop to fetch first. A message that nobody fetched stays in the app for the next start.
    own(run, "_stop_adapters_inbound")
        .call::<()>("", [run])
        .await?;
    for adapter in adapters(run).await? {
        tell(&adapter, "set_message_handler", [Value::Null]).await?;
    }
    Ok(())
}

/// The seconds until the time limit.
fn left(limit: Instant) -> f64 {
    limit
        .saturating_duration_since(Instant::now())
        .as_secs_f64()
}

async fn settle(run: &Live<'_>, budget: Option<f64>, reason: &Value) -> Done<()> {
    let all = owners(run).await?;
    own(run, "stop_managed_turns")
        .call::<Value>("", (run, reason))
        .await?;
    let mut tasks = Vec::new();
    for owner in &all {
        let stop = "gateway.session_llm_oneshot:stop";
        owner.function::<Value>(stop, [owner]).await?;
    }
    for owner in &all {
        let of_owner = own(run, "_authority_tasks").part_of("", [owner]).await?;
        tasks.extend(of_owner.items().await?);
    }
    let most: f64 = own(run, "TURN_SETTLE_SECONDS").field("").await?;
    let seconds = match budget {
        Some(budget) => {
            let kept: f64 = own(run, "STOP_TAIL_RESERVE_SECONDS").field("").await?;
            most.min(budget - kept).max(0.0)
        }
        None => most,
    };
    let limit = Instant::now() + Duration::try_from_secs_f64(seconds).unwrap_or_default();
    wait_for_turns(run, &tasks, seconds).await?;
    for owner in &all {
        let join = "gateway.session_runtime_workers:join_authority_work";
        let joined = owner.function::<Value>(join, (owner, left(limit))).await;
        if let Err(error) = joined {
            if !is_a(run, &error, &["builtins:TimeoutError"]).await? {
                return Err(error);
            }
            let profile = profile_of(owner).await?;
            tracing::warn!(
                "Profile {profile} still has live writers at shutdown; its admissions stay for recovery"
            );
        }
    }
    // The apps are still there, so a person can hear that a turn is lost.
    let grace = run.other("gateway.session_unattended_unknown:NOTICE_SHUTDOWN_GRACE_S");
    let grace = left(limit).min(grace.field("").await?).max(0.0);
    let notices = "gateway.session_unattended_unknown:drain_lost_turn_notices";
    let notices: Vec<_> = all
        .iter()
        .map(|owner| crate::gateway::busy::made(notices, &(owner, grace)))
        .collect();
    run.made_by("asyncio:gather", notices).await?;
    for owner in owners(run).await? {
        let end = Object::name("gateway.session_acp_lifecycle:end_idle_acp_sessions");
        let end = run.function::<Value>("asyncio:to_thread", (end, &owner));
        if except(end.await)?.is_err() {
            let profile = profile_of(&owner).await?;
            tracing::warn!("ACP sessions of {profile} not ended at shutdown");
        }
    }
    if let Some(tickets) = run.child("session_ticket_store").await? {
        tell(&tickets, "revoke", ()).await?;
    }
    if let Some(api) = run.child("session_api").await? {
        let stop = "gateway.run_api:stop_gateway_api";
        run.function::<Value>(stop, [api]).await?;
    }
    Ok(())
}

async fn profile_of(owner: &Live<'_>) -> Done<String> {
    let profile: Option<Value> = owner.known_field("profile_id").await?;
    Ok(profile.map_or_else(|| "?".to_owned(), |profile| str_of(&profile)))
}

/// Waits for the turns. One that needs more time goes on alone, and the next start looks at it.
async fn wait_for_turns(run: &Live<'_>, tasks: &[Live<'_>], seconds: f64) -> Done<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    if seconds > 0.0 {
        let wait = run.other("asyncio:wait");
        let named = json!({"timeout": seconds});
        wait.make_named("", [tasks], named).await?;
    }
    let mut late = 0;
    for task in tasks {
        // Without a time to wait, Hermes takes each task for a late one.
        if seconds <= 0.0 || !task.says("done", ()).await? {
            late += 1;
        } else if !task.says("cancelled", ()).await? {
            task.make("exception", ()).await?;
        }
    }
    if late > 0 {
        tracing::warn!(
            "{late} authority task(s) did not settle within {seconds:.0}s; left for recovery"
        );
    }
    Ok(())
}
