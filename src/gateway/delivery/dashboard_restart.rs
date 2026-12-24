//! The dashboard restarts the gateway that it runs in. The old gateway leaves a file about it, and the new one reads it,
//! so that the dashboard can say how the restart ended.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Result;
use crate::gateway::{
    files::write_json,
    rules::{HermesError, Rule, live::Live, values::HermesPath},
    time::seconds,
};

const FILE: &str = "gateway-restart.record.json";
/// No program asks for longer than this how a restart ended.
const LIFE: f64 = 600.0;
/// 2^53: a time that a `float` holds without a loss.
const MOST_TIME: f64 = 9_007_199_254_740_992.0;
const IDENTITY: &str = "gateway.action_handoff:_process_identity";

/// The number of a program and its start time. Together they name one program, also when the number comes again.
type Program = (i32, i64);

/// The file about a restart.
#[derive(Debug, Deserialize, Serialize)]
struct Restart {
    action: Program,
    spawner: Program,
    spawned_at: f64,
    #[serde(default)]
    successor: Option<Program>,
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.action_handoff:_process_identity",
        &[],
        |call, pid: i64| async {
            let start = "gateway.action_handoff:get_process_start_time";
            let start: Value = Live::argument(call, "pid").function(start, [pid]).await?;
            Ok((!start.is_null()).then(|| json!([pid, start])))
        }
    ),
    plain!(
        "gateway.action_handoff:_is_identity",
        &[],
        |_call, value: Value| {
            serde_json::from_value(value).is_ok_and(|program| is_program(&program))
        }
    ),
    plain!(
        "gateway.action_handoff:_read_restart_record",
        &[],
        |_call, path: HermesPath| json!(Restart::read(&path.path))
    ),
    flow!(
        "gateway.action_handoff:_reap_restart",
        &[],
        |call, path: HermesPath, action: Program| async {
            let program = Live::argument(call, "proc");
            // Only the program that started the restart can see that it failed.
            let wait = program.call_named::<i64>("wait", (), json!({ "timeout": LIFE }));
            let code = match wait.await {
                Err(error) if error.is("subprocess:TimeoutExpired") => {
                    let later = "hermes_cli._subprocess_compat:reap_in_background";
                    return program.other(later).run("", [&program]).await;
                }
                code => code?,
            };
            if code == 0 {
                return Ok(());
            }
            let path = path.path;
            let work = async {
                if Restart::read(&path).is_some_and(|restart| restart.action == action) {
                    fs::remove_file(&path).map_err(|error| HermesError::os(&error))?;
                }
                Ok(())
            };
            if let Err(error) = locked(&program, &path, work).await {
                let pid: Value = program.field("pid").await?;
                known(error)?;
                tracing::warn!("Could not invalidate failed restart pid {pid}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.action_handoff:track_restart",
        &[],
        |call, log_dir: HermesPath, target_home: Option<String>| async {
            let program = Live::argument(call, "proc");
            match track(&program, &log_dir.path, target_home).await {
                Err(error) => {
                    let pid: Value = program.field("pid").await?;
                    known(error)?;
                    tracing::warn!("Could not record gateway restart pid {pid}");
                    Ok(false)
                }
                is_tracked => is_tracked,
            }
        }
    ),
    plain!(
        "gateway.action_handoff:_may_succeed",
        &[],
        |_call, record: Restart, me: Program| record.may_be(me)
    ),
    flow!(
        "gateway.action_handoff:bind_restart_record",
        &[],
        |call| async {
            let any = Live::name(call, "builtins:str");
            let home = "gateway.action_handoff:get_process_hermes_home";
            let HermesPath { path: home } = any.function(home, ()).await?;
            if let Err(error) = bind(&any, &home).await {
                known(error)?;
                tracing::warn!("Could not bind gateway restart record");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.action_handoff:restart_successor_result",
        &[],
        |call, log_dir: HermesPath| async {
            let any = Live::argument(call, "log_dir");
            let restart = Restart::read(&log_dir.path.join(FILE));
            let (Some(restart), true) = (restart, owns(&any, log_dir.path.parent()).await?) else {
                return Ok(Value::Null);
            };
            let me = me(&any).await?;
            let Some(me) = me.filter(|me| restart.successor == Some(*me) && restart.may_be(*me))
            else {
                return Ok(Value::Null);
            };
            let pid = restart.action.0;
            // A program that ended but is not removed yet still has its start time.
            let is_alive = "gateway.action_handoff:_pid_exists";
            let is_running = me != restart.action
                && program(&any, pid.into()).await? == Some(restart.action)
                && any.other(is_alive).says("", [pid]).await?;
            Ok(if is_running {
                json!({"pid": pid, "exit_code": null, "running": true})
            } else {
                json!({"pid": pid, "exit_code": 0})
            })
        }
    ),
];

fn is_program(program: &Program) -> bool {
    program.0 > 0 && program.1 >= 0
}

/// `except OSError`: another error goes on.
fn known(error: HermesError) -> Result<()> {
    let is_known = error.has("errno") || error.is("builtins:TimeoutError");
    if is_known { Ok(()) } else { Err(error) }
}

impl Restart {
    /// `None` for a file that is not there or not in order.
    fn read(path: &Path) -> Option<Self> {
        let restart: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        let is_good = is_program(&restart.action)
            && is_program(&restart.spawner)
            && restart.successor.as_ref().is_none_or(is_program)
            && (0.0..=MOST_TIME).contains(&restart.spawned_at);
        is_good.then_some(restart)
    }

    /// Whether this program can be the new gateway: it started in time, and not before the restart.
    fn may_be(&self, me: Program) -> bool {
        let age = seconds() - self.spawned_at;
        me != self.spawner && (0.0..=LIFE).contains(&age) && me.1 >= self.action.1
    }

    fn write(&self, path: &Path) -> Result<()> {
        write_json(path, self).map_err(|error| HermesError::os(&error))
    }
}

async fn program(any: &Live<'_>, pid: i64) -> Result<Option<Program>> {
    any.function(IDENTITY, [pid]).await
}

/// The program that this function runs in.
async fn me(any: &Live<'_>) -> Result<Option<Program>> {
    let pid: i64 = any.function("os:getpid", ()).await?;
    program(any, pid).await
}

/// Whether this gateway owns the home.
async fn owns(any: &Live<'_>, home: Option<&Path>) -> Result<bool> {
    let Some(home) = home else {
        return Ok(false);
    };
    let owner = any.other("gateway.action_handoff:process_ownership");
    let path = home.to_owned();
    owner.says("owns", [HermesPath { path }]).await
}

/// Does the work while no other program works with the file. `gateway.action_handoff:_record_lock` of Hermes.
async fn locked<T>(
    any: &Live<'_>,
    path: &Path,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    let lock = HermesPath {
        path: path.with_extension("lock"),
    };
    let wait = json!({ "timeout": 1 });
    let lock: Option<i64> = any
        .other("pm.filesystem:lock_path")
        .call_named("", [lock], wait)
        .await?;
    let Some(lock) = lock else {
        return Err(HermesError::new(
            "builtins:TimeoutError",
            "Restart record busy",
        ));
    };
    let done = work.await;
    any.other("os:close").run("", [lock]).await?;
    done
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(()),
    }
}

/// Writes the file about a restart of this gateway, and waits for its end in another thread.
async fn track(program_started: &Live<'_>, logs: &Path, target: Option<String>) -> Result<bool> {
    let any = program_started;
    let path = logs.join(FILE);
    let home = logs.parent();
    let mut is_own = false;
    if let (Some(target), Some(home)) = (target, home) {
        let real = async |path: &Path| {
            let path = HermesPath {
                path: path.to_owned(),
            };
            any.function::<HermesPath>("gateway.action_handoff:canonical_home", [path])
                .await
        };
        is_own =
            real(Path::new(&target)).await? == real(home).await? && owns(any, Some(home)).await?;
    }
    if !is_own && !path.exists() {
        return Ok(false);
    }
    let work = async {
        // A new restart takes the place of the old one, also when it is for another home.
        remove(&path)?;
        if !is_own {
            return Ok(false);
        }
        let pid: i64 = any.field("pid").await?;
        let action = program(any, pid).await?;
        let spawner = me(any).await?;
        let (Some(action), Some(spawner)) = (action, spawner) else {
            return Ok(false);
        };
        let restart = Restart {
            action,
            spawner,
            spawned_at: seconds(),
            successor: None,
        };
        restart.write(&path)?;
        let wait = any.other("gateway.action_handoff:_reap_restart");
        let about = json!({
            "args": [any, HermesPath { path: path.clone() }, action],
            "name": format!("reap-restart-{pid}"),
        });
        let thread = any.other("agent.memory_provider:spawn_context_thread");
        let started = async {
            thread
                .part_of_named("", [wait], about)
                .await?
                .run("start", ())
                .await
        };
        match started.await {
            Err(error) if error.is("builtins:RuntimeError") => {
                remove(&path)?;
                Ok(false)
            }
            started => started.map(|()| true),
        }
    };
    locked(any, &path, work).await
}

/// The first gateway after a restart writes its name into the file, or removes the file.
async fn bind(any: &Live<'_>, home: &Path) -> Result<()> {
    let path = home.join("logs").join(FILE);
    if !path.is_file() || !owns(any, Some(home)).await? {
        return Ok(());
    }
    let work = async {
        let Some(mut restart) = Restart::read(&path) else {
            return Ok(());
        };
        let me = me(any).await?;
        if let Some(me) = me.filter(|me| restart.successor.is_none() && restart.may_be(*me)) {
            restart.successor = Some(me);
            match restart.write(&path) {
                Ok(()) => return Ok(()),
                Err(error) => known(error)?,
            }
            tracing::warn!("Could not claim gateway restart record");
        }
        fs::remove_file(&path).map_err(|error| HermesError::os(&error))
    };
    locked(any, &path, work).await
}
