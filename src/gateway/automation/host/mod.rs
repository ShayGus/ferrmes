//! The program beside the gateway that runs the turns of the dashboard, when the user asks for that. The gateway
//! starts it, sends it its work as lines of JSON, and starts it again after a crash. The objects of Python keep the
//! program and the open requests, because the older server reads them too.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::{Done, except},
    automation::rooms::hosted::loads,
    python::strip,
    rules::{HermesError, Rule, live::Live, macros::flow, values::HermesPath},
    turn::tools::tell,
};

pub(in crate::gateway::automation) mod frames;
pub(in crate::gateway::automation) mod life;
pub(in crate::gateway::automation) mod parent;

/// The name in the module of Hermes.
macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.host_supervisor:", $name)
    };
}
use here;

const RUNTIME_ERROR: &str = "builtins:RuntimeError";
/// These arguments stay in Python.
const KEPT: &[&str] = &["cb", "handler", "proc"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(here!("_repo_root"), |call| async {
        let near = Live::name(call, here!("project_root_str"));
        let path: String = near.call("", ()).await?;
        Done::Ok(HermesPath { path: path.into() })
    }),
    flow!(
        here!("_check_output"),
        |call, argv: Value, kwargs: Value| async {
            let near = Live::name(call, "subprocess:check_output");
            output(&near, argv, kwargs).await
        }
    ),
    flow!(here!("_build_sha"), |call| async {
        let near = Live::name(call, here!("inspect_git"));
        build(&near).await
    }),
    flow!(here!("_call_logged"), |call, failure: String| async {
        let (work, frame) = (Live::argument(call, "cb"), Live::argument(call, "frame"));
        call_or_log(&work, json!(frame), &failure).await
    })
    .keeps(KEPT),
    flow!(here!("_pid_alive"), |call, pid: i64| async {
        let look = Live::name(call, here!("pid_exists_stdlib"));
        Ok(pid > 0 && look.call("", [pid]).await?)
    }),
    flow!(
        here!("_signal_pid"),
        |call, pid: i64, sig: Value, label: String| async {
            let kill = Live::name(call, "os:kill");
            let sent = except(tell(&kill, "", (pid, sig)).await)?;
            if let Err(error) = &sent
                && !error.is("builtins:ProcessLookupError")
            {
                tracing::debug!("failed to {label} compute host pid={pid}");
            }
            Ok(sent.is_ok())
        }
    ),
    flow!(here!("_pid_command"), |call, pid: i64| async {
        let near = Live::name(call, here!("_check_output"));
        command(&near, pid).await
    }),
    flow!(here!("is_compute_host_identity"), |call, pid: i64| async {
        let look = Live::name(call, here!("_pid_command"));
        let command: String = look.call("", [pid]).await?;
        Ok(command.contains("tui_gateway.compute_host"))
    }),
];

/// What a short program writes. It is an empty text after any problem.
async fn output(near: &Live<'_>, argv: Value, more: Value) -> Done<String> {
    let mut named = json!({
        "stdin": -3, "text": true, "encoding": "utf-8", "errors": "replace", "stderr": -3,
        "timeout": 2,
    });
    if let (Value::Object(named), Value::Object(more)) = (&mut named, more) {
        named.extend(more);
    }
    let run = near.other("subprocess:check_output");
    let text = except(run.call_named::<String>("", [argv], named).await)?;
    Ok(text.map_or_default(|text| strip(&text).to_owned()))
}

/// The version of the code. The program beside the gateway must have the same one.
async fn build(near: &Live<'_>) -> Done<String> {
    let root: HermesPath = near.function(here!("_repo_root"), ()).await?;
    let look = near.other(here!("inspect_git"));
    let git = look.part_of_named("", (), json!({"cwd": root})).await?;
    let mut version = String::new();
    if git.field("usable").await? {
        let argv = ["git", "rev-parse", "HEAD"];
        let named = json!({"cwd": root.path});
        let run = near.other(here!("_check_output"));
        version = run.call_named("", [argv], named).await?;
    }
    if version.is_empty() {
        "unknown".clone_into(&mut version);
    }
    Ok(version)
}

/// The command line of a process.
async fn command(near: &Live<'_>, pid: i64) -> Done<String> {
    if pid <= 0 {
        return Ok(String::new());
    }
    if let Ok(line) = std::fs::read(format!("/proc/{pid}/cmdline"))
        && !line.is_empty()
    {
        let line: Vec<_> = line
            .into_iter()
            .map(|byte| if byte == 0 { b' ' } else { byte })
            .collect();
        return Ok(String::from_utf8_lossy(&line).into_owned());
    }
    let argv = ["ps", "-p", &pid.to_string(), "-o", "command="];
    near.function(here!("_check_output"), [argv]).await
}

/// Writes a problem with the lines of its code into the log.
async fn log_error(near: &Live<'_>, line: &str, error: &HermesError) -> Done<()> {
    let log = near.other(here!("logger"));
    log.call_named::<()>("error", ("%s", line), json!({"exc_info": error}))
        .await
}

/// Gives a frame to somebody who waits for it. A problem there goes only into the log.
async fn call_or_log(work: &Live<'_>, frame: Value, line: &str) -> Done<()> {
    match except(tell(work, "", [frame]).await)? {
        Ok(()) => Ok(()),
        Err(error) => log_error(work, line, &error).await,
    }
}

fn runtime_error(text: impl Into<String>) -> HermesError {
    HermesError::new(RUNTIME_ERROR, text.into())
}
