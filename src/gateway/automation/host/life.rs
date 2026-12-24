//! The start and the end of the program beside the gateway. A file names the program, so the next gateway can end one
//! that stayed after a crash.

use std::{path::Path, time::Duration};

use serde_json::{Value, json};
use tokio::time::sleep;

use super::{KEPT, frames::Host, here, log_error, runtime_error};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::made,
    files::replace_file,
    python::{json_dumps, parse, repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Object, Tuple},
    },
    turn::tools::{or_nothing, quiet, tell},
};

const RESPAWN: &str = here!("HostSupervisor._maybe_respawn_after_crash.<locals>._respawn");
const SIGTERM: i64 = 15;
const SIGKILL: i64 = 9;
/// The time in which more crashes than allowed end the new starts.
const CRASHES: f64 = 300.0;
/// The time between two looks at a process that must end.
const LOOK: Duration = Duration::from_millis(50);

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(here!("HostSupervisor.pid"), |call| async {
        Host::of(call).pid().await
    }),
    flow!(here!("HostSupervisor.is_running"), |call| async {
        let host = Host::of(call);
        let Some(process) = host.0.child("_proc").await? else {
            return Ok(false);
        };
        let code: Value = process.call("poll", ()).await?;
        Ok(code.is_null() && !host.0.field::<bool>("_stopped_respawning").await?)
    }),
    flow!(here!("HostSupervisor.start"), |call| async {
        let host = Host::of(call).0;
        let start = async {
            if host.call("is_running", ()).await? {
                return Ok(());
            }
            host.set("_closing", false).await?;
            tell(&host, "reconcile_startup_orphan", ()).await?;
            let named = json!({"reason": "startup"});
            host.call_named("_spawn_locked", (), named).await
        };
        host.hold("_lock", start).await
    }),
    flow!(here!("HostSupervisor.shutdown"), |call| async {
        Host::of(call).stop().await
    }),
    flow!(
        here!("HostSupervisor.reconcile_startup_orphan"),
        |call| async { Host::of(call).end_old().await }
    ),
    flow!(
        here!("HostSupervisor._spawn_locked"),
        |call, reason: String| async { Host::of(call).spawn(&reason).await }
    ),
    flow!(here!("HostSupervisor._validate_hello"), |call| async {
        Host::of(call).check_hello().await
    }),
    flow!(here!("HostSupervisor._persist_registry"), |call| async {
        Host::of(call).write_registry().await
    }),
    flow!(here!("HostSupervisor._remove_registry"), |call| async {
        let path: HermesPath = Host::of(call).0.field("registry_path").await?;
        match std::fs::remove_file(path.path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                tracing::debug!("failed to remove compute host registry");
            }
            _ => {}
        }
        Done::Ok(())
    }),
    flow!(here!("HostSupervisor._wait_for_exit"), |call| async {
        Host::of(call).wait(&Live::argument(call, "proc")).await
    })
    .keeps(KEPT),
    flow!(
        here!("HostSupervisor._maybe_respawn_after_crash"),
        |call| async { Host::of(call).start_again().await }
    ),
    inner!(RESPAWN, |call, delay: f64| async {
        sleep(Duration::from_secs_f64(delay)).await;
        let host = Host::of(call).0;
        let start = async {
            if host.field("_closing").await?
                || host.field("_stopped_respawning").await?
                || host.child("_proc").await?.is_some()
            {
                return Ok(());
            }
            let named = json!({"reason": "crash"});
            let started = host.call_named::<()>("_spawn_locked", (), named).await;
            match except(started)? {
                Ok(()) => Ok(()),
                Err(error) => log_error(&host, "compute host respawn failed", &error).await,
            }
        };
        host.hold("_lock", start).await
    }),
    flow!(
        here!("HostSupervisor._terminate_pid"),
        |call, pid: i64, timeout: f64| async {
            let any = Live::argument(call, "self");
            let (send, look) = (here!("_signal_pid"), here!("_pid_alive"));
            if !any.function(send, (pid, SIGTERM, "SIGTERM")).await? {
                return Ok(());
            }
            let end = tokio::time::Instant::now() + Duration::from_secs_f64(timeout.max(0.0));
            while any.function(look, [pid]).await? {
                if tokio::time::Instant::now() >= end {
                    return tell(&any.other(send), "", (pid, SIGKILL, "SIGKILL")).await;
                }
                sleep(LOOK).await;
            }
            Ok(())
        }
    ),
    flow!(here!("HostSupervisor._terminate_process"), |call| async {
        end(&Live::argument(call, "proc")).await
    })
    .keeps(KEPT),
];

/// The seconds that Hermes gives the program for its end.
fn time_to_stop() -> Object {
    Object::name(here!("_SHUTDOWN_TIMEOUT_SECS"))
}

/// Ends a process, first softly.
async fn end(process: &Live<'_>) -> Done<()> {
    let code: Value = process.call("poll", ()).await?;
    if !code.is_null() {
        return Ok(());
    }
    let softly = async {
        tell(process, "terminate", ()).await?;
        let named = json!({"timeout": time_to_stop()});
        process.call_named::<()>("wait", (), named).await
    };
    if quiet(softly.await)?.is_some() {
        return Ok(());
    }
    quiet(tell(process, "kill", ()).await)?;
    let named = json!({"timeout": 2});
    quiet(process.call_named::<()>("wait", (), named).await)?;
    Ok(())
}

impl<'a> Host<'a> {
    async fn pid(&self) -> Done<i64> {
        let Some(process) = self.0.child("_proc").await? else {
            return Ok(0);
        };
        let pid: Option<i64> = process.field("pid").await?;
        Ok(pid.unwrap_or_default())
    }

    async fn stop(&self) -> Done<()> {
        let close = async {
            self.0.set("_closing", true).await?;
            self.0.child("_proc").await
        };
        let Some(process) = self.0.hold("_lock", close).await? else {
            return Ok(());
        };
        let softly = async {
            let code: Value = process.call("poll", ()).await?;
            if code.is_null() && process.child("stdin").await?.is_some() {
                let id = format!("shutdown-{}", uuid::Uuid::new_v4().simple());
                let frame = json!({"type": "shutdown", "request_id": id});
                tell(&self.0, "_send_frame", [frame]).await?;
                let named = json!({"timeout": time_to_stop()});
                process.call_named::<()>("wait", (), named).await?;
            }
            Done::Ok(())
        };
        let done = match softly.await {
            // Also a cancel must remove the file.
            Err(error) if error.is_cancel() => Err(error),
            Err(_) => tell(&self.0, "_terminate_process", [process]).await,
            Ok(()) => Ok(()),
        };
        tell(&self.0, "_remove_registry", ()).await?;
        done
    }

    /// Ends the program of a gateway that is gone. Another program can have its number now, and that one stays.
    async fn end_old(&self) -> Done<&'static str> {
        let path: HermesPath = self.0.field("registry_path").await?;
        let text = match std::fs::read(path.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok("none"),
            text => text.ok().and_then(|text| String::from_utf8(text).ok()),
        };
        let data = text.and_then(|text| parse(&text).ok());
        let data = data.filter(|data| !data.is_null());
        let pid = data.as_ref().and_then(|data| match &data["host_pid"] {
            Value::String(pid) => pid.trim().parse().ok(),
            pid => pid.as_i64(),
        });
        let pid = pid.unwrap_or_default();
        let is_alive = async {
            Ok::<_, HermesError>(pid > 0 && self.0.function(here!("_pid_alive"), [pid]).await?)
        };
        let outcome = if data.is_none() {
            "invalid-registry"
        } else if !is_alive.await? {
            "not-running"
        } else if !self.0.call("_pid_matches_compute_host", [pid]).await? {
            "pid-reuse-ignored"
        } else {
            let named = json!({"timeout": time_to_stop()});
            self.0
                .call_named::<()>("_terminate_pid", [pid], named)
                .await?;
            "terminated"
        };
        tell(&self.0, "_remove_registry", ()).await?;
        Ok(outcome)
    }

    /// The settings of the system for the program. They stay in Python, because they can have keys of the user.
    async fn environment(&self) -> Done<Live<'a>> {
        let own = json!({"inherit_credentials": true});
        let base = self.0.other(here!("hermes_subprocess_env"));
        let base = base.part_of_named("", (), own).await?;
        let more = self.0.child("env").await?;
        let base = made(
            "operator:or_",
            &(base, made("builtins:dict", &[Object::name("os:environ")])),
        );
        let env = match more {
            Some(more) => made("operator:or_", &(base, more)),
            None => base,
        };
        let env = self.0.other("builtins:dict").part_of("", [env]).await?;
        let beat: Value = self.0.field("heartbeat_secs").await?;
        env.put("", "HERMES_COMPUTE_HOST_HEARTBEAT_SECS", str_of(&beat))
            .await?;
        let root: HermesPath = self.0.function(here!("_repo_root"), ()).await?;
        let root = root.path.to_string_lossy().into_owned();
        let paths: Option<String> = env.call("get", ["PYTHONPATH"]).await?;
        let paths = match paths {
            Some(paths) if paths.split(':').any(|path| path == root) => paths,
            Some(paths) => format!("{root}:{paths}"),
            None => root,
        };
        env.put("", "PYTHONPATH", paths).await?;
        Ok(env)
    }

    /// Starts the program and waits until it says hello.
    async fn spawn(&self, reason: &str) -> Done<()> {
        if self.0.field("_stopped_respawning").await? {
            return Err(runtime_error(
                "compute host respawn disabled after crash loop",
            ));
        }
        tell(&self.0, "_hello_event.clear", ()).await?;
        self.0.set("_hello", json!({})).await?;
        let env = self.environment().await?;
        let named = json!({
            "cwd": made("builtins:str", &[self.later("cwd")]), "env": env, "stdin": -1, "stdout": -1,
            "stderr": -1, "text": true, "encoding": "utf-8", "errors": "replace", "bufsize": 1,
            // It ends when its parent ends, and it saves the chats before that.
            "start_new_session": true,
        });
        let new = self.0.other("subprocess:Popen");
        let process = new.part_of_named("", [self.later("argv")], named).await?;
        self.0.set("_proc", &process).await?;
        let threads = [
            ("_drain_stdout", "compute-host-stdout"),
            ("_drain_stderr", "compute-host-stderr"),
            ("_wait_for_exit", "compute-host-wait"),
        ];
        for (work, name) in threads {
            self.thread(self.later(work), vec![json!(process)], name)
                .await?;
        }
        let named = json!({"timeout": Object::name(here!("_HELLO_TIMEOUT_SECS"))});
        if !self
            .0
            .call_named::<bool>("_hello_event.wait", (), named)
            .await?
        {
            tell(&self.0, "_terminate_process", [&process]).await?;
            let lines: Vec<Value> = self.0.field("_stderr_tail").await?;
            let last = json!(lines[lines.len().saturating_sub(5)..]);
            let text = format!("compute host did not send hello; stderr={}", repr(&last));
            return Err(runtime_error(text));
        }
        tell(&self.0, "_validate_hello", ()).await?;
        tell(&self.0, "_persist_registry", ()).await?;
        let pid: Value = process.field("pid").await?;
        tracing::info!("compute host started pid={} reason={reason}", str_of(&pid));
        Ok(())
    }

    /// Whether the program works in the same home and with the same code.
    async fn check_hello(&self) -> Done<()> {
        let hello: Dictionary = self.0.field("_hello").await?;
        if hello.0.is_empty() {
            return Err(runtime_error("compute host missing hello"));
        }
        let home = or_nothing(&hello.value("hermes_home"));
        let own: String = self.0.field("expected_hermes_home").await?;
        if !home.is_empty() && home != own {
            let text = format!("compute host HERMES_HOME mismatch: {home} != {own}");
            return Err(runtime_error(text));
        }
        let version = or_nothing(&hello.value("build_sha"));
        let own: String = self.0.field("expected_build_sha").await?;
        if own != "unknown" && !["", "unknown", &own].contains(&version.as_str()) {
            let text = format!("compute host build mismatch: {version} != {own}");
            return Err(runtime_error(text));
        }
        Ok(())
    }

    async fn write_registry(&self) -> Done<()> {
        let path: HermesPath = self.0.field("registry_path").await?;
        let hello: Dictionary = self.0.field("_hello").await?;
        let argv: Value = self.0.field("argv").await?;
        let now: f64 = self.0.function("time:time", ()).await?;
        let pid: i64 = self.0.field("pid").await?;
        // The keys are in the order of the alphabet.
        let line = json_dumps(&json!({
            "argv": argv, "boot_id": hello.some("boot_id").unwrap_or(&json!("")),
            "build_sha": hello.some("build_sha").unwrap_or(&json!("")), "host_pid": pid,
            "started_at": now,
        }));
        let line = line.map_err(|error| runtime_error(error.to_string()))?;
        let path: &Path = &path.path;
        let write = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        let write = write.and_then(|()| {
            replace_file(path, |file| {
                std::io::Write::write_all(file, line.as_bytes())
            })
        });
        write.map_err(|error| HermesError::os(&error))
    }

    /// Waits for the end of the program. An end that nobody asked for is a crash.
    async fn wait(&self, process: &Live<'a>) -> Done<()> {
        let code: Value = process.call("wait", ()).await?;
        if self.0.field("_closing").await? {
            return Ok(());
        }
        let forget = async {
            let own = self.0.child("_proc").await?;
            let is_own = match own {
                Some(own) => own.same(process).await?,
                None => false,
            };
            if is_own {
                self.0.set("_proc", Value::Null).await?;
            }
            Ok(is_own)
        };
        if !self.0.hold("_lock", forget).await? {
            return Ok(());
        }
        tell(&self.0, "_remove_registry", ()).await?;
        let named = json!({
            "reason": "crash", "message": format!("compute host exited with code {}", str_of(&code)),
        });
        self.0
            .call_named::<()>("_fail_pending_turns", (), named)
            .await?;
        tell(&self.0, "_maybe_respawn_after_crash", ()).await
    }

    /// Starts the program again after a crash, but not without end.
    async fn start_again(&self) -> Done<()> {
        let now: f64 = self.0.function("time:monotonic", ()).await?;
        let mut times: Vec<f64> = self.0.field("_restart_times").await?;
        times.retain(|time| now - time <= CRASHES);
        let most: usize = self.0.field("respawn_max").await?;
        if times.len() >= most {
            self.0.set("_restart_times", times).await?;
            self.0.set("_stopped_respawning", true).await?;
            tracing::error!(
                "compute host crash loop: max {most} restarts per 5min reached; not respawning"
            );
            return Ok(());
        }
        let delay = (0..times.len()).fold(0.25_f64, |delay, _| (delay * 2.0).min(5.0));
        times.push(now);
        self.0.set("_restart_times", times).await?;
        let known = json!({"self": self.0, "delay": delay});
        let start = must(self.0.callback(RESPAWN, known, &[]).await?)?;
        let name = "compute-host-respawn";
        self.thread(json!(start), Vec::new(), name).await
    }

    /// Starts work in a thread that ends with the gateway.
    async fn thread(&self, work: Value, items: Vec<Value>, name: &str) -> Done<()> {
        let args = Tuple { items };
        let named = json!({"target": work, "args": args, "name": name, "daemon": true});
        let new = self.0.other("threading:Thread");
        let thread = new.part_of_named("", (), named).await?;
        tell(&thread, "start", ()).await
    }
}
