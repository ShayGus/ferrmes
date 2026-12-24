//! Small parts of a restart: the message to the user, the program that starts the gateway again, and the notes for the
//! next gateway. They are the files `restart_ack.py`, `restart_launch.py`, `restart_notice.py`,
//! `restart_watcher_env.py` and `run_active_work_verb.py` of Hermes.
//!
//! A gateway without a service manager starts a small program before it ends. That program waits for its end, and then
//! starts it again.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use serde_json::{Value, json};

use super::homes::AnyPath;
use crate::gateway::{
    commands::{
        quoting::quote,
        step::{Step, except},
    },
    files::{make_folder, replace_file},
    python::{is_true, str_of, whole_number, write_json_line},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Truth, Tuple, is_word},
    },
};

const MARKER: &str = ".restart_pending.json";
const MARKER_HOME: &str = "gateway.restart_notice:get_process_hermes_home()";
const TIME: &str = "gateway.restart_notice:time.time()";
const ROOT: &str = "hermes_cli._startup_fast:project_root_str()";
const HOME: &str = "hermes_constants:get_hermes_home()";
const HANDLER: &str = "gateway.run_active_work_verb:active_work_verb.<locals>._handler";
const COLLECT: &str =
    "gateway.run_active_work_verb:active_work_verb.<locals>._handler.<locals>._collect";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.restart_ack:send_restart_ack", |call, ack: String| async {
        let runner = Live::argument(call, "runner");
        let (adapter, event) = (Live::optional(call, "adapter"), Live::argument(call, "event"));
        match adapter {
            Some(adapter) => tell(&runner, &adapter, &event, &ack).await,
            None => Ok(false),
        }
    }),
    plain!("gateway.restart_launch:restart_abort_message", &[], |call, command_name: String| {
        format!(
            "⚠️ /restart was not started: this install can no longer find a working copy of Hermes to relaunch itself \
             with — the app was probably updated or moved while the gateway kept running. The gateway is still up and \
             serving. Reopen Hermes Desktop, or run `{command_name} gateway restart` from a terminal."
        )
    }),
    flow!("gateway.restart_launch:plan_detached_restart", |call, windows: Truth| async {
        let near = Live::name(call, "gateway.restart_launch:DetachedRestart");
        let Some(program) = Live::optional(call, "hermes_cmd") else {
            return Ok(None);
        };
        if !program.is_true().await? {
            return Ok(None);
        }
        if windows.0 {
            let environment = json!({"environ": call.get::<Value>("environ")});
            return near.other("gateway.restart_launch:windows_restart_plan").make_named("", [program], environment).await;
        }
        let words: Vec<String> = near.function("builtins:list", [program]).await?;
        let is_there = words.first().is_some_and(|word| fs::symlink_metadata(word).is_ok());
        let shell = near.other("hermes_platform.resolver:locate_command");
        if !is_there || !shell.part_of("", ["bash"]).await?.field::<bool>("found").await? {
            return Ok(None);
        }
        near.make_named("", (), json!({"command": Tuple { items: words }})).await
    }),
    plain!("gateway.restart_notice:planned_restart_marker_path", &[MARKER_HOME], |call| {
        let home: Option<AnyPath> = call.get("home")?;
        let AnyPath(home) = home.or_else(|| call.need(MARKER_HOME))?;
        HermesPath { path: home.join(MARKER) }
    }),
    plain!(
        "gateway.restart_notice:write_planned_restart_marker",
        &[MARKER_HOME, TIME],
        |call, via_service: Truth, detached: Truth| {
            let AnyPath(home) = call.need(MARKER_HOME)?;
            let note = json!({
                "requested_at": call.need::<Value>(TIME)?, "via_service": via_service.0, "detached": detached.0,
            });
            let written = make_folder(&home)
                .and_then(|()| replace_file(&home.join(MARKER), |file| write_json_line(file, &note)));
            if let Err(error) = written {
                tracing::debug!(
                    "Could not record the planned restart; home channels get no online notice: {error}"
                );
            }
        }
    )
    .alone(),
    plain!("gateway.restart_watcher_env:_running_checkout_root", &[ROOT], |call| {
        let root: PathBuf = call.need(ROOT)?;
        let is_installed = root.components().any(|part| {
            matches!(part, Component::Normal(part) if part == "site-packages" || part == "dist-packages")
        });
        (!is_installed).then_some(root)
    }),
    // The environment has keys, so it stays in Python.
    flow!("gateway.restart_watcher_env:keep_running_checkout_importable", |call| async {
        let environment = Live::argument(call, "watcher_env");
        let root = "gateway.restart_watcher_env:_running_checkout_root";
        let root: Option<String> = environment.function(root, ()).await?;
        if let Some(root) = root.filter(|root| !root.is_empty()) {
            let known: String = environment.call("get", ["PYTHONPATH", ""]).await?;
            let mut folders: Vec<&str> = known.split(':').filter(|folder| !folder.is_empty()).collect();
            if !folders.contains(&root.as_str()) {
                folders.insert(0, &root);
                environment.put("", "PYTHONPATH", folders.join(":")).await?;
            }
        }
        Ok::<_, HermesError>(environment)
    })
    .keeps(&["watcher_env"]),
    plain!("gateway.restart_watcher_env:_detached_restart_log_path", &[HOME], |call| {
        let AnyPath(home) = call.need(HOME)?;
        log_file(&home).map(|path| HermesPath { path })
    }),
    plain!(
        "gateway.restart_watcher_env:detached_restart_shell",
        &[HOME],
        |call, cmd: String, current_pid: i64, restart_after_s: Value| {
            let AnyPath(home) = call.need(HOME)?;
            command_line(&cmd, current_pid, whole_number(&restart_after_s)?, log_file(&home).as_deref())
        }
    )
    .alone(),
    flow!("gateway.run_active_work_verb:_profile_units", |call, profile: String, units: Vec<Value>| async {
        units_of(&Live::argument(call, "runner"), &profile, units).await
    }),
    flow!("gateway.run_active_work_verb:active_work_verb", |call| async {
        let runner = Live::argument(call, "runner");
        let known = json!({"runner": &runner, "loop": Live::argument(call, "loop")});
        runner.callback(HANDLER, known, &["params"]).await
    }),
    // The control socket asks from a thread, and only the event loop may look at the work.
    Rule::flow(HANDLER, &[], |call| {
        Box::pin(async move {
            let params: Value = call.get("params")?;
            let profile = params.get("profile").and_then(Value::as_str).filter(|profile| !profile.is_empty());
            Some(Answer::result(ask(&Live::argument(&call, "runner"), profile).await))
        })
    }),
    Rule::flow(COLLECT, &[], |call| {
        Box::pin(async move {
            let profile: Option<String> = call.get("profile")?;
            let (runner, answer) = (Live::argument(&call, "runner"), Live::argument(&call, "answer"));
            let work = work_of(&runner, profile.as_deref()).await;
            let found = work.as_ref().map_or(Value::Null, Clone::clone);
            let done: Step<Value> = answer.call("set_result", [found]).await;
            Some(Answer::result(work.and(done)))
        })
    }),
];

/// Sends the answer to `/restart` now, because the gateway ends soon. Returns whether it arrived.
async fn tell(runner: &Live<'_>, adapter: &Live<'_>, event: &Live<'_>, text: &str) -> Step<bool> {
    let app: Value = adapter.field("platform").await?;
    if is_word(&app, "local") {
        return Ok(false);
    }
    let metadata: Value = runner.call("_reply_metadata", [event]).await?;
    let metadata: Value = runner
        .function("gateway.restart_ack:_mark_notify_metadata", [metadata])
        .await?;
    let send = async {
        let chat: Value = event.field("source.chat_id").await?;
        let anchor: Value = runner.call("_reply_anchor_for_event", [event]).await?;
        let named = json!({"reply_to": anchor, "metadata": metadata});
        let send = adapter.later_named("send", (chat, text), named).await?;
        let wait = runner.other("gateway.restart_ack:asyncio.wait_for");
        wait.make_named("", [send], json!({"timeout": 10})).await
    };
    let answer = match except(send.await)? {
        Ok(answer) => answer,
        Err(error) => {
            tracing::warn!(
                "Could not send the /restart acknowledgement before shutdown: {}",
                error.text()
            );
            return Ok(false);
        }
    };
    let field = async |name: &str| match &answer {
        Some(answer) => Ok(answer.known_field::<Value>(name).await?.unwrap_or_default()),
        None => Ok::<_, HermesError>(Value::Null),
    };
    if is_true(&field("success").await?) {
        return Ok(true);
    }
    // The message can have arrived although the answer of the app came too late. A second one would be too much.
    let error = field("error").await?;
    let is = async |kind: &str| {
        let kind = format!("gateway.restart_ack:BasePlatformAdapter.{kind}");
        runner
            .function::<Value>(&kind, [&error])
            .await
            .map(|answer| is_true(&answer))
    };
    let was_never_sent = is_true(&field("retryable").await?) || is("_is_retryable_error").await?;
    Ok(!was_never_sent && is("_is_timeout_error").await?)
}

fn log_file(home: &Path) -> Option<PathBuf> {
    let folder = home.join("logs");
    fs::create_dir_all(&folder).ok()?;
    Some(folder.join("detached-restart.log"))
}

/// The line for a shell that waits for the end of this gateway and starts it again. Its output goes to a file, because
/// no gateway is there to write down an error.
fn command_line(program: &str, pid: i64, seconds: i64, log: Option<&Path>) -> String {
    let wait = format!(
        "deadline=$(( $(date +%s) + {seconds} )); while kill -0 {pid} 2>/dev/null && [ $(date +%s) -lt $deadline ]; \
         do sleep 0.2; done; "
    );
    let Some(log) = log else {
        return format!("{wait}{program} gateway restart");
    };
    let log = quote(&log.to_string_lossy());
    // The shell does not run a command when it cannot open the file for its output.
    format!(
        "{wait}if : >> {log} 2>/dev/null; then {program} gateway restart >> {log} 2>&1; echo \"detached restart \
         exited with status $?\" >> {log}; else {program} gateway restart; fi"
    )
}

/// What the end of one profile would stop: its chats, its jobs and its side work. The work of its helpers goes on.
async fn units_of(runner: &Live<'_>, profile: &str, units: Vec<Value>) -> Step<Vec<Value>> {
    let space: String = runner
        .function("gateway.session:_session_key_namespace", [profile])
        .await?;
    let start = format!("{space}:");
    let is_own = |unit: &Value| {
        let session = unit
            .get("session")
            .filter(|session| is_true(session))
            .map(str_of);
        unit.get("kind").is_some_and(|kind| kind == "chat")
            && session.is_some_and(|chat| chat.starts_with(&start))
    };
    let mut found: Vec<Value> = units.into_iter().filter(is_own).collect();
    let home = match runner.child("_served_profile_homes").await? {
        Some(homes) => homes.call("get", [profile]).await?,
        None => Value::Null,
    };
    let authority = match runner.child("session_authorities").await? {
        Some(authorities) if !home.is_null() => authorities.make("for_home", [home]).await?,
        _ => None,
    };
    let workers = "gateway.session_runtime_workers:managed_worker_units";
    found.extend(runner.function::<Vec<Value>>(workers, [&authority]).await?);
    let Some(authority) = authority else {
        return Ok(found);
    };
    let jobs = match authority.child("_cron_cancellations").await? {
        Some(jobs) => jobs.length().await?,
        None => 0,
    };
    let side = runner
        .other("gateway.session_runtime_workers:side_agents")
        .part_of("", [&authority])
        .await?;
    let pid: i64 = runner
        .function("gateway.run_active_work_verb:os.getpid", ())
        .await?;
    found.extend(vec![
        json!({"kind": "cron", "job_id": "?", "pid": pid});
        jobs
    ]);
    found.extend(vec![
        json!({"kind": "side_agent", "pid": pid});
        side.length().await?
    ]);
    Ok(found)
}

/// Everything that a stop of the gateway, or of one profile, would stop now.
async fn work_of(runner: &Live<'_>, profile: Option<&str>) -> Step<Value> {
    let units: Value = runner.call("_describe_active_work", ()).await?;
    let units: Value = runner.function("builtins:list", [units]).await?;
    let units: Vec<Value> = runner
        .function(
            "gateway.session_runtime_workers:annotate_waiting_prompts",
            (runner, units),
        )
        .await?;
    Ok(if let Some(profile) = profile {
        let units = units_of(runner, profile, units).await?;
        json!({"active_agents": units.len(), "active_work": units, "profile": profile})
    } else {
        let count: Value = runner.call("_active_work_count", ()).await?;
        json!({"active_agents": count, "active_work": units})
    })
}

async fn ask(runner: &Live<'_>, profile: Option<&str>) -> Step<Value> {
    let answer = runner
        .other("concurrent.futures:Future")
        .part_of("", ())
        .await?;
    let known = json!({"runner": runner, "profile": profile, "answer": answer});
    let collect = runner.callback(COLLECT, known, &[]).await?;
    runner
        .given("loop")
        .call::<Value>("call_soon_threadsafe", [collect])
        .await?;
    let mut work: Value = except(answer.call("result", [5.0]).await)?.unwrap_or_default();
    if work.is_null() {
        let text = "active-work: the gateway loop did not answer";
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    work["pid"] = runner
        .function("gateway.run_active_work_verb:os.getpid", ())
        .await?;
    Ok(work)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_waits_for_the_gateway() {
        let line = command_line("hermes", 7, 65, Some(Path::new("/a b/x.log")));
        assert!(
            line.starts_with("deadline=$(( $(date +%s) + 65 )); while kill -0 7 2>/dev/null && ")
        );
        assert!(line.ends_with(
            "done; if : >> '/a b/x.log' 2>/dev/null; then hermes gateway restart >> '/a b/x.log' 2>&1; echo \
             \"detached restart exited with status $?\" >> '/a b/x.log'; else hermes gateway restart; fi"
        ));
    }
}
