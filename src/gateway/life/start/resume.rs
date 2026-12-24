//! The turns that a restart cut. The gateway goes on with each one, one time for each cut.

use serde_json::{Value, json};

use super::{
    CREATE_TASK, NOW, PENDING, method,
    objects::{is_on, state, things},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{equal, is_true, str_of},
    rules::{HermesError, Rule, live::Live},
};

const TASKS: &str = "_startup_restore_tasks";
const TOKEN: &str = "gateway.run_restored_delivery:resume_interruption_token";
const HOME_OF: &str = "_authorization_home_for_source";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._resume_pending_candidates",
        |runner, platform: Value| async {
            let find = "gateway.run_restored_delivery:resume_pending_candidates";
            runner.made_by(find, (runner, platform)).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._resume_owner_authorized",
        |runner, session_key: Value| async {
            let source = runner.given("source");
            let ask = runner.call::<Value>("_is_user_authorized_for_source", [source]);
            let key = str_of(&session_key);
            match except(ask.await)? {
                Ok(answer) if is_true(&answer) => return Ok(true),
                Ok(_) => tracing::warn!(
                    "Skipping auto-resume for {key}: session owner is no longer authorized under the current allowlist"
                ),
                Err(error) => {
                    let error = error.text();
                    tracing::warn!(
                        "Skipping auto-resume for {key}: authorization check failed: {error}"
                    );
                }
            }
            Ok::<_, HermesError>(false)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._schedule_resume_pending_sessions",
        |runner, platform: Value| async {
            let mut candidates = runner.given("candidates").child("").await?;
            if candidates.is_none() {
                candidates = runner
                    .make("_resume_pending_candidates", [platform])
                    .await?;
            }
            let Some(candidates) = candidates else {
                return Ok(0);
            };
            let started = runner.given("started").child("").await?;
            let claims = state(runner, "_resume_interruption_claims", json!({})).await?;
            let mut ready = find_ready(runner, &candidates, &claims, started.is_some()).await?;
            if started.is_none() {
                ready = wait_for_owners(runner, ready).await?;
            }
            let mut count = 0;
            for turn in ready {
                let key: Value = turn.entry.field("session_key").await?;
                let is_allowed: Value = runner
                    .call("_resume_owner_authorized", (&key, &turn.source))
                    .await?;
                if !is_true(&is_allowed) {
                    continue;
                }
                let task = start(runner, &turn, &key, &claims).await?;
                if is_on(runner, "_startup_restore_in_progress").await? {
                    if runner.child(TASKS).await?.is_none() {
                        runner.set(TASKS, json!([])).await?;
                    }
                    let tasks = runner.part(TASKS).await?;
                    tasks.call::<Value>("append", [&task]).await?;
                }
                if let Some(started) = &started {
                    started.call::<Value>("append", [&task]).await?;
                }
                count += 1;
            }
            if count > 0 {
                tracing::info!("Scheduled auto-resume for {count} restart-interrupted session(s)");
            }
            Ok::<_, HermesError>(count)
        }
    ),
];

/// A turn that can go on: its entry in the list of the chats, where the message came from, and the chat app.
struct Turn<'a> {
    entry: Live<'a>,
    source: Option<Live<'a>>,
    adapter: Option<Live<'a>>,
}

/// The turns that can go on now. A chat app can connect many times, and no turn goes on twice for the same cut.
async fn find_ready<'a>(
    runner: &Live<'a>,
    candidates: &Live<'a>,
    claims: &Live<'a>,
    is_second_look: bool,
) -> Step<Vec<Turn<'a>>> {
    let window: Value = runner
        .function("gateway.run:_auto_continue_freshness_window", ())
        .await?;
    let mut ready = Vec::new();
    for entry in things(candidates).await? {
        let key: Value = entry.field("session_key").await?;
        let last: Value = claims.call("get", [key]).await?;
        let token: Value = runner.function(TOKEN, [&entry]).await?;
        if equal(&last, &token) {
            continue;
        }
        let can_go_on = runner.other("gateway.run_restored_delivery:resumable");
        let named = json!({"recheck": is_second_look});
        let turn = can_go_on
            .make_named("", (runner, &entry, &window), named)
            .await?;
        if let Some(turn) = turn
            && turn.is_true().await?
        {
            ready.push(Turn {
                entry,
                source: turn.item(0).await?,
                adapter: turn.item(1).await?,
            });
        }
    }
    Ok(ready)
}

/// Takes out the turns whose list of allowed users is not read yet. Another task reads it and goes on with them.
async fn wait_for_owners<'a>(runner: &Live<'a>, ready: Vec<Turn<'a>>) -> Step<Vec<Turn<'a>>> {
    let sources: Vec<_> = ready.iter().map(|turn| &turn.source).collect();
    let homes = runner
        .make("_unready_authorization_homes", [sources])
        .await?;
    let Some(homes) = homes else {
        return Ok(ready);
    };
    if !homes.is_true().await? {
        return Ok(ready);
    }
    let (mut now, mut later) = (Vec::new(), Vec::new());
    for turn in ready {
        let home: Value = runner.call(HOME_OF, [&turn.source]).await?;
        if homes.call("__contains__", [home]).await? {
            later.push(turn.entry);
        } else {
            now.push(turn);
        }
    }
    let work = runner
        .later("_resume_candidates_when_prepared", (homes, later))
        .await?;
    let task = keep(runner, work).await?;
    if is_on(runner, "_startup_restore_in_progress").await? {
        let mut tasks = match runner.child(TASKS).await? {
            Some(tasks) => things(&tasks).await?,
            None => Vec::new(),
        };
        tasks.push(task);
        runner.set(TASKS, tasks).await?;
    }
    Ok(now)
}

/// Starts a task, and the gateway stops it at its end.
async fn keep<'a>(runner: &Live<'a>, work: Option<Live<'a>>) -> Step<Live<'a>> {
    let task = runner.other(CREATE_TASK).later("", [work]).await?;
    let task = runner.later("_retain_background_task", [task]).await?;
    task.ok_or_else(|| HermesError::new("builtins:TypeError", "there is no task"))
}

/// Goes on with a turn. It takes the place of the agent first, so that a new message waits.
async fn start<'a>(
    runner: &Live<'a>,
    turn: &Turn<'a>,
    key: &Value,
    claims: &Live<'a>,
) -> Step<Live<'a>> {
    let token: Value = runner.function(TOKEN, [&turn.entry]).await?;
    let now: Value = runner.function(NOW, ()).await?;
    let state = runner.part_of("_session_state", [key]).await?;
    claims.put("", key, &token).await?;
    let place = state.part("turn").await?;
    place.set("agent", runner.other(PENDING)).await?;
    place.set("started_ts", &now).await?;
    let note = "gateway.run_startup:note_running_chat_owner";
    runner
        .function::<Value>(note, (runner, key, &turn.source))
        .await?;
    runner.call::<Value>("_persist_active_agents", ()).await?;
    // The turn itself says to the agent why it goes on, so the message has no text.
    let about = json!({
        "resume_interruption": token,
        "resume_session_id": turn.entry.field::<Value>("session_id").await?,
        "resume_claim_ts": now,
    });
    let event = json!({
        "text": "", "message_type": runner.other("gateway.run_startup:MessageType.TEXT"), "source": turn.source,
        "internal": true, "metadata": about,
    });
    let event = runner
        .other("gateway.run_startup:MessageEvent")
        .part_of_named("", (), event)
        .await?;
    let work = runner
        .later("_run_startup_resume_event", (&turn.adapter, event, key))
        .await?;
    keep(runner, work).await
}
