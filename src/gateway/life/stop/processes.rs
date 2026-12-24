//! The programs that the agents started. At the end of the gateway all of them end, and `/stop` ends those of one chat.

use serde_json::{Value, json};

use super::objects::things;
use crate::gateway::{
    commands::step::{Step, except},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Set, is_word, members},
    },
};

const SWEEP: &str = "gateway.run_shutdown:GatewayShutdownMixin._stop_kill_tool_subprocesses";
const PROGRAMS: &str = "terminal_backends.process_registry:process_registry";
const KILL: &str = "gateway.stop_processes:_kill";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(SWEEP, |call, phase: String| async {
        sweep(&Live::name(call, PROGRAMS), &phase).await
    }),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._stop_kill_tool_subprocesses_off_loop",
        |call, phase: String| async {
            let thread = Live::name(call, "gateway.run_shutdown:asyncio.to_thread");
            // These steps wait for programs. The gateway still answers other questions in this time.
            thread.call::<Value>("", (thread.other(SWEEP), phase)).await
        }
    ),
    flow!("gateway.stop_processes:chat_process_ids", |call| async {
        let programs = Live::name(call, PROGRAMS);
        let list = programs.other("builtins:list");
        let mut keys = Vec::new();
        for name in ["session_keys", "conversation_ids"] {
            let Items(found): Items<Value> = list.call("", [Live::argument(call, name)]).await?;
            keys.extend(found.into_iter().filter_map(|key| match key {
                Value::String(key) if !key.is_empty() => Some(key),
                _ => None,
            }));
        }
        let find = async {
            let mut found = Vec::new();
            for group in ["_running", "_finished"] {
                let group = programs.part_of(&format!("{group}.values"), ()).await?;
                for program in things(&group).await? {
                    let key: Value = program.field("session_key").await?;
                    if !key
                        .as_str()
                        .is_some_and(|key| keys.iter().any(|known| known == key))
                    {
                        continue;
                    }
                    let place: Value = program.field("sandbox_key").await?;
                    let is_visible: Value = programs
                        .function("terminal_backends.hosted_scope:sandbox_visible", [place])
                        .await?;
                    let has_ended: Value = program.field("exited").await?;
                    // The programs that an ended one started can still run.
                    if is_true(&is_visible)
                        && (!is_true(&has_ended)
                            || is_true(&program.field("_scope_stop_pending").await?))
                    {
                        found.push(program.field::<Value>("id").await?);
                    }
                }
            }
            Ok(found)
        };
        let items = programs.hold("_lock", find).await?;
        Ok::<_, HermesError>(Set {
            items,
            is_frozen: true,
        })
    }),
    flow!(KILL, |call, ids: Set<Value>| async {
        let programs = Live::name(call, PROGRAMS);
        let mut count = 0;
        for id in ids.items {
            let how = json!({"source": "gateway.stop", "consume_output": false});
            let result: Value = programs.call_named("kill_process", [id], how).await?;
            let state = result.get("status").cloned().unwrap_or_default();
            let is_gone = is_word(&state, "killed") || is_word(&state, "already_exited");
            count += i64::from(is_gone && result.get("scope_stop_failed").is_none());
        }
        Ok::<_, HermesError>(count)
    }),
    flow!("gateway.stop_processes:stop_chat_processes", |call,
                                                         ids: Set<
        Value,
    >| async {
        if ids.items.is_empty() {
            return Ok(0);
        }
        let thread = Live::name(call, "gateway.stop_processes:asyncio.to_thread");
        thread.call::<i64>("", (thread.other(KILL), ids)).await
    }),
    flow!(
        "gateway.stop_processes:stopped_reply",
        |call, key: String, killed: i64| async {
            let translate = Live::name(call, "gateway.stop_processes:t");
            let mut text: String = translate.call("", [key]).await?;
            if killed != 0 {
                let programs = ["gateway.stop.processes_stopped"];
                let programs: String = translate
                    .call_named("", programs, json!({"count": killed}))
                    .await?;
                text = format!("{text}\n{programs}");
            }
            let reply = "gateway.stop_processes:EphemeralReply";
            translate.made_by(reply, [text]).await
        }
    ),
];

/// The result of a step that must not stop the other steps.
fn quiet<T>(label: &str, phase: &str, result: Step<T>) -> Step<Option<T>> {
    Ok(match except(result)? {
        Ok(done) => Some(done),
        Err(error) => {
            tracing::debug!("{label} ({phase}) error: {}", error.text());
            None
        }
    })
}

/// Ends all programs, helpers, sandboxes and browsers. It gives the timed jobs that lost their program.
async fn sweep(programs: &Live<'_>, phase: &str) -> Step<Value> {
    let kill = async {
        let source = json!({"source": "gateway_shutdown"});
        let count: i64 = programs.call_named("kill_all", (), source).await?;
        if count != 0 {
            tracing::info!("Shutdown ({phase}): killed {count} tool subprocess(es)");
        }
        Ok(())
    };
    quiet("process_registry.kill_all", phase, kill.await)?;
    // A job that lost its program can still write an answer. It must not count as a success.
    let reason = format!(
        "Gateway shutdown ({phase}) killed the job's tool subprocess before the run finished."
    );
    let mark = async {
        let mark = "cron.scheduler:mark_running_jobs_interrupted";
        let jobs: Value = programs.function(mark, [reason]).await?;
        let names = members(&jobs)
            .into_iter()
            .flatten()
            .map(|job| job.as_str().map_or_else(|| job.to_string(), str::to_owned));
        let names: Vec<_> = names.collect();
        if !names.is_empty() {
            let (count, names) = (names.len(), names.join(", "));
            tracing::warn!(
                "Shutdown ({phase}): marked {count} in-flight cron job(s) interrupted: {names}"
            );
        }
        Ok(jobs)
    };
    let jobs = quiet("mark_running_jobs_interrupted", phase, mark.await)?;
    let stop = async {
        let how = json!({"reason": format!("gateway shutdown ({phase})"), "resumable": true});
        let stop = programs.other("agent.subagents.background:interrupt_all");
        let count: i64 = stop.call_named("", (), how).await?;
        if count != 0 {
            tracing::info!("Shutdown ({phase}): interrupted {count} background delegation(s)");
        }
        Ok(())
    };
    quiet("async interrupt_all", phase, stop.await)?;
    for (label, clean) in [
        (
            "cleanup_all_environments",
            "terminal_backends.lifecycle:cleanup_all_environments",
        ),
        (
            "cleanup_all_browsers",
            "browser.session_lifecycle:cleanup_all_browsers",
        ),
    ] {
        quiet(label, phase, programs.function::<Value>(clean, ()).await)?;
    }
    Ok(jobs.filter(is_true).unwrap_or_else(|| json!([])))
}
