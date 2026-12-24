//! The agents at the end of the gateway: they stop, their conversations go into the store, and their programs,
//! browsers and connections close. Each step has a time limit, because a memory service that hangs must not keep the
//! gateway open.

use serde_json::{Value, json};

use super::{
    PENDING, interrupt, log,
    objects::{is_on, method as method_of, pairs, text_of},
};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

const WAIT_FOR: &str = "gateway.run_shutdown:asyncio.wait_for";
const CLEAN_LATER: &str = "gateway.run_shutdown:GatewayShutdownMixin._defer_agent_cleanup_until_future_done.<locals>._cleanup_when_done";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}
/// The tasks that clean up after an agent.
const TASKS: &str = "_deferred_agent_cleanup_tasks";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "GatewayShutdownMixin._interrupt_running_agents",
        |runner, reason: Value| async { interrupt_all(runner, &reason).await }
    ),
    method!(
        "GatewayShutdownMixin._shutdown_interrupt_reason",
        |runner| async {
            let reason = if is_on(runner, "_restart_requested").await? {
                "gateway.run:_INTERRUPT_REASON_GATEWAY_RESTART"
            } else {
                "gateway.run:_INTERRUPT_REASON_GATEWAY_SHUTDOWN"
            };
            runner.other(reason).field::<Value>("").await
        }
    ),
    method!(
        "GatewayShutdownMixin._mark_running_sessions_resume_pending",
        |runner, log_prefix: String| async { mark(runner, &log_prefix).await }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._flush_agent_transcript_at_shutdown",
        |call| async {
            if let Some(agent) = Live::optional(call, "agent")
                && let Err(error) = except(save(&agent).await)?
            {
                tracing::debug!("Shutdown transcript flush failed: {}", error.text());
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._finalize_shutdown_agents",
        |runner| async {
            for (key, agent) in pairs(&runner.given("active_agents")).await? {
                runner
                    .call::<Value>("_flush_agent_transcript_at_shutdown", [&agent])
                    .await?;
                let id = match &agent {
                    Some(agent) => agent.known_field::<Value>("session_id").await?,
                    None => None,
                };
                let about = json!({
                    "session_id": id, "platform": "gateway", "reason": "shutdown", "session_key": key,
                });
                let messages: Value = runner
                    .call_named("_finalize_session_off_loop", (), about)
                    .await?;
                // The chat apps are still connected.
                let named = json!({"session_key": key});
                let deliver =
                    runner.call_named::<Value>("_deliver_session_end_messages", [messages], named);
                if let Err(error) = except(deliver.await)? {
                    let key = text_of(runner, &key).await?;
                    let text = format!("Session-end plugin message delivery failed for {key}");
                    log(runner, "debug", &text, &error).await?;
                }
                let named = json!({"context": "shutdown finalize", "session_key": key});
                runner
                    .call_named::<Value>("_cleanup_agent_resources_off_loop", [agent], named)
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._should_emit_long_running_notification",
        |runner, session_key: Option<String>| async {
            let Some(agent) = runner.given("agent").child("").await? else {
                return Ok(false);
            };
            if let Some(task) = runner.given("executor_task").child("").await?
                && task.call("done", ()).await?
            {
                return Ok(false);
            }
            // After "your task will be interrupted", a "still working" is wrong.
            if is_on(runner, "_draining").await? || is_on(runner, "_restart_requested").await? {
                return Ok(false);
            }
            let Some(key) = session_key.filter(|key| !key.is_empty()) else {
                return Ok(true);
            };
            // `/new` can give the chat to another agent in the middle of the work.
            let state = runner.make("_peek_session_state", [key]).await?;
            let current = match state {
                Some(state) => state.child("turn.agent").await?,
                None => None,
            };
            match current {
                Some(current) => current.same(&agent).await,
                None => Ok(false),
            }
        }
    ),
    method!(
        "GatewayShutdownMixin._defer_agent_cleanup_until_future_done",
        |runner, context: Value| async {
            let (future, agent) = (runner.given("future"), runner.given("agent"));
            runner
                .call::<Value>("_track_deferred_agent_worker", (&future, &agent))
                .await?;
            let tasks = if let Some(tasks) = runner.child(TASKS).await? {
                tasks
            } else {
                let tasks = runner.other("builtins:set").part_of("", ()).await?;
                runner.set(TASKS, &tasks).await?;
                tasks
            };
            let known =
                json!({"self": runner, "future": future, "agent": agent, "context": context});
            let Some(clean) = runner.callback(CLEAN_LATER, known, &[]).await? else {
                return Ok(());
            };
            let clean = clean.later("", ()).await?;
            let start = runner.other("gateway.run_shutdown:asyncio.create_task");
            let task = start.later("", [clean]).await?;
            runner
                .call::<Value>("_track_task_in", (tasks, task))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(CLEAN_LATER, |call, context: String| async {
        let runner = Live::argument(call, "self");
        let shield = runner.other("gateway.run_shutdown:asyncio.shield");
        // The agent still works in a thread, and it needs its connections until it ends.
        match shield.make("", [runner.given("future")]).await {
            Err(error) if error.class_name() == "CancelledError" => return Ok(()),
            done => {
                if let Err(error) = except(done)? {
                    let label = label(&context);
                    let error = error.text();
                    tracing::debug!("Deferred agent worker{label} finished with an error: {error}");
                }
            }
        }
        runner
            .call_named::<Value>(
                "_cleanup_agent_resources_off_loop",
                [runner.given("agent")],
                json!({"context": context}),
            )
            .await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewayShutdownMixin._cleanup_agent_resources_off_loop",
        |runner, context: String, session_key: Value| async {
            let Some(agent) = runner.given("agent").child("").await? else {
                return Ok(());
            };
            if context.starts_with("shutdown") || context == "session expiry" {
                // The conversation goes on after the restart, so it does not end here.
                drop(except(agent.set("_end_session_on_close", false).await)?);
            }
            let limit: Value = runner.field("_CLEANUP_TIMEOUT_S").await?;
            let work = async {
                let args = (
                    runner.part("_run_release_in_profile_scope").await?,
                    runner.part("_cleanup_agent_resources").await?,
                    Tuple { items: [&agent] },
                    session_key,
                );
                let work = runner.later("_run_housekeeping_in_executor", args).await?;
                runner
                    .other(WAIT_FOR)
                    .call_named::<Value>("", [work], json!({"timeout": limit}))
                    .await
            };
            let Err(error) = except(work.await)? else {
                return Ok(());
            };
            let label = label(&context);
            if is_a(runner, &error, &["builtins:TimeoutError"]).await? {
                let limit = text_of(runner, &limit).await?;
                tracing::warn!(
                    "Agent resource cleanup{label} exceeded {limit}s; proceeding without blocking the event loop (the \
                     worker thread is left to finish on its own). (#53175)"
                );
            } else {
                let error = error.text();
                tracing::warn!("Agent resource cleanup{label} failed: {error} (#53175)");
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._cleanup_agent_resources",
        |call| async {
            let Some(agent) = Live::optional(call, "agent") else {
                return Ok(());
            };
            drop(except(end_memory(&agent).await)?);
            let close = async {
                match agent.child("close").await? {
                    Some(close) => close.call::<Value>("", ()).await,
                    None => Ok(Value::Null),
                }
            };
            drop(except(close.await)?);
            // Connections of threads that ended stay open until somebody closes them.
            let clean = "agent.auxiliary_client:cleanup_stale_async_clients";
            drop(except(agent.function::<Value>(clean, ()).await)?);
            Ok::<_, HermesError>(())
        }
    ),
];

fn label(context: &str) -> String {
    if context.is_empty() {
        String::new()
    } else {
        format!(" ({context})")
    }
}

/// Stops each agent that works now. A worker program, a request to the HTTP server and a side agent have their own way.
async fn interrupt_all(runner: &Live<'_>, reason: &Value) -> Step<()> {
    let pending = runner.other(PENDING);
    for (key, agent) in pairs(&runner.part("_running_agents").await?).await? {
        let Some(agent) = agent else {
            continue;
        };
        if agent.same(&pending).await? {
            continue;
        }
        match except(interrupt(runner, &agent, reason).await)? {
            Ok(()) => {
                let key = text_of(runner, &key).await?;
                tracing::debug!("Interrupted running agent for session {key} during shutdown");
            }
            Err(error) => {
                let error = error.text();
                tracing::debug!("Failed interrupting agent during shutdown: {error}");
            }
        }
    }
    let managed = "gateway.run_shutdown:stop_managed_turns";
    let side = "gateway.run_shutdown:interrupt_side_agents";
    let counts: [(i64, &str); 4] = [
        (
            runner.call("_interrupt_api_server_runs", [reason]).await?,
            "api_server run(s)",
        ),
        (
            runner
                .call("_interrupt_deferred_agent_workers", [reason])
                .await?,
            "deferred agent worker(s)",
        ),
        (
            runner.function(managed, (runner, reason)).await?,
            "managed-worker turn(s)",
        ),
        (
            runner.function(side, (runner, reason)).await?,
            "side agent(s)",
        ),
    ];
    for (count, what) in counts {
        if count != 0 {
            tracing::debug!("Interrupted {count} {what} during shutdown");
        }
    }
    Ok(())
}

/// Notes in the store that these chats have an open answer. The next gateway goes on with them, also when the service
/// manager kills this one.
async fn mark(runner: &Live<'_>, label: &str) -> Step<Vec<Value>> {
    let reason = if is_on(runner, "_restart_requested").await? {
        "restart_timeout"
    } else {
        "shutdown_timeout"
    };
    let pending = runner.other(PENDING);
    let mut marked = Vec::new();
    for (key, agent) in pairs(&runner.part("_running_agents").await?).await? {
        if let Some(agent) = &agent
            && agent.same(&pending).await?
        {
            continue;
        }
        let is_left_out: Value = runner.call("_restart_resume_skipped", [&key]).await?;
        if is_true(&is_left_out) {
            continue;
        }
        let mark = "async_session_store.mark_resume_pending";
        match except(runner.call::<Value>(mark, (&key, reason)).await)? {
            Ok(_) => marked.push(key),
            Err(error) => {
                let key = text_of(runner, &key).await?;
                tracing::debug!("{label} failed for {key}: {}", error.text());
            }
        }
    }
    Ok(marked)
}

/// Writes the conversation of an agent that did not come to the end of its answer. Its last steps with tools are only in
/// the memory. When the store is broken, they go into a file.
async fn save(agent: &Live<'_>) -> Step<()> {
    let Some(flush) = method_of(agent, "_flush_messages_to_session_db").await? else {
        return Ok(());
    };
    let Some(messages) = agent.child("_session_messages").await? else {
        return Ok(());
    };
    if !messages.is_one_of(&["builtins:list"]).await? || messages.length().await? == 0 {
        return Ok(());
    }
    if let Some(strip) = method_of(agent, "_drop_trailing_empty_response_scaffolding").await? {
        // The gateway asked again after an empty answer. The next answer must not read these questions.
        drop(except(strip.call::<Value>("", [&messages]).await)?);
    }
    if let Err(error) = except(flush.call::<Value>("", [&messages]).await)? {
        let (error, count) = (error.text(), messages.length().await?);
        tracing::warn!(
            "Shutdown transcript flush failed ({error}); preserving {count} in-memory message(s) to recovery snapshot"
        );
        let id: Option<Value> = agent.known_field("session_id").await?;
        agent
            .function::<Value>(
                "gateway.shutdown_flush:flush_agent_history_to_file",
                (id, &messages),
            )
            .await?;
    }
    Ok(())
}

/// Writes what the memory service still has, and tells it that the conversation ends.
async fn end_memory(agent: &Live<'_>) -> Step<()> {
    let Some(end) = agent.child("shutdown_memory_provider").await? else {
        return Ok(());
    };
    if let Some(memory) = agent.child("_memory_manager").await? {
        // A `/new` that does not wait any longer drops the agent. This claim leaves the end of the memory to us.
        let claim = json!({"session_end": true});
        drop(except(
            memory
                .call_named::<Value>("claim_teardown", (), claim)
                .await,
        )?);
        let wait = json!({"timeout": 10});
        drop(except(
            memory.call_named::<Value>("flush_pending", (), wait).await,
        )?);
    }
    let messages = agent.child("_session_messages").await?;
    if let Some(messages) = messages
        && messages.is_one_of(&["builtins:list"]).await?
    {
        end.call::<Value>("", [messages]).await?;
    } else {
        end.call::<Value>("", ()).await?;
    }
    Ok(())
}
