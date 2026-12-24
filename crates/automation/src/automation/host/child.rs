//! The program beside the gateway, from its own side: it reads the lines of the gateway and ends with it.

use clap::Command;
use serde_json::{Value, json};

use super::here;
use crate::{
    access::ask::{Done, is_a},
    busy::{NONE, made},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Object,
    },
    turn::tools::{arguments, given, inside, is_dict, new, quiet, set_all, tell},
};

macro_rules! child {
    ($name:literal) => {
        concat!("tui_gateway.compute_host:", $name)
    };
}

const STOP: &str = child!("run_host.<locals>._signal_handler");
const READ: &str = child!("run_host.<locals>._reader");
const NO_SINK: &str = here!("HostSupervisor.__init__.<locals>.<lambda>");
/// These arguments stay in Python.
const KEPT: &[&str] = &["_frame", "_obj", "host", "shutting_down", "stdin", "stdout"];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        here!("HostSupervisor.__init__"),
        |call, argv: Option<Vec<Value>>, autostart: bool| async {
            let this = Live::argument(call, "self");
            set_all(&this, &supervisor(&this, argv).await?).await?;
            if autostart {
                tell(&this, "start", ()).await?;
            }
            Ok(())
        }
    ),
    inner!(NO_SINK, |_call| async { Ok(()) }).keeps(KEPT),
    flow!(child!("run_host"), |call| async {
        let near = Live::name(call, child!("sys.stdout"));
        let settings = near.other("os:environ");
        settings.put("", "HERMES_COMPUTE_HOST_CHILD", "1").await?;
        // The bytes of the lines, because the text layer of Windows reads ahead.
        let input = near.other(child!("sys.stdin"));
        let input = match (Live::optional(call, "stdin"), input.child("buffer").await?) {
            (Some(input), _) | (None, Some(input)) => input,
            (None, None) => input,
        };
        let output = Live::optional(call, "stdout").unwrap_or_else(|| near.clone());
        let output = json!({"stdout": output});
        let host = near.other(child!("ComputeHost"));
        let host = host.part_of_named("", (), output).await?;
        let clients = |name: &str| near.other(&format!("tui_gateway.server:{name}"));
        let gateway = inside(&host, "_transport");
        // A message for all clients goes to the gateway, which has them.
        tell(&clients("register_live_transport"), "", [&gateway]).await?;
        quiet(listen(&host).await)?;
        tell(&host, "emit", [hello(&host)]).await?;
        let known = json!({"host": host, "stdin": input});
        let reader = json!({
            "target": near.callback(READ, known, &[]).await?,
            "name": "compute-host-control-reader", "daemon": true,
        });
        let reader = near
            .other(child!("threading.Thread"))
            .part_of_named("", (), reader)
            .await?;
        tell(&reader, "start", ()).await?;
        let wait = async {
            while !host.call::<bool>("_closed.wait", [0.2]).await? {
                if !reader.call::<bool>("is_alive", ()).await? {
                    break;
                }
            }
            Ok::<_, HermesError>(())
        };
        let done = wait.await;
        tell(&clients("unregister_live_transport"), "", [&gateway]).await?;
        let end = json!({"reason": "stdin_closed", "wait": 2.0});
        host.call_named::<()>("shutdown", (), end).await?;
        done
    })
    .keeps(KEPT),
    inner!(STOP, |call| async {
        let is_ending = Live::argument(call, "shutting_down");
        if is_ending.call("is_set", ()).await? {
            return Ok(());
        }
        tell(&is_ending, "set", ()).await?;
        let why = json!({"reason": "sigterm"});
        let host = Live::argument(call, "host");
        host.call_named::<()>("shutdown", (), why).await?;
        Err(HermesError::new("builtins:SystemExit", 0))
    })
    .keeps(KEPT),
    inner!(READ, |call| async {
        let host = Live::argument(call, "host");
        let lines = host.made_by("builtins:iter", [given("stdin")]).await?;
        while let Some(line) = host.made_by("builtins:next", (&lines, Value::Null)).await? {
            if host.call("_closed.is_set", ()).await? {
                break;
            }
            let say =
                |text: String| tell(&host, "emit", [json!({"type": "error", "message": text})]);
            let frame = match host.made_by("json:loads", [line]).await {
                Err(error) if is_a(&host, &error, &["json:JSONDecodeError"]).await? => {
                    say(format!("invalid json: {}", error.text())).await?;
                    continue;
                }
                frame => frame?,
            };
            let is_right = match &frame {
                Some(frame) => is_dict(frame).await?,
                None => false,
            };
            let Some(frame) = frame.filter(|_| is_right) else {
                say("frame must be an object".to_owned()).await?;
                continue;
            };
            tell(&host, "handle_frame", [&frame]).await?;
            let kind: Value = frame.call("get", ["type"]).await?;
            if kind == "shutdown" {
                host.function::<()>("os:_exit", [0]).await?;
            }
            if host.call("_closed.is_set", ()).await? {
                break;
            }
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(child!("main"), |call, argv: Option<Vec<String>>| async {
        let near = Live::name(call, child!("run_host"));
        let about = "Dashboard compute-host process";
        let command = Command::new("compute_host.py").about(about);
        arguments(&near, command, argv).await?;
        tell(&near, "", ()).await?;
        Ok(0)
    }),
];

/// The fields of a new object for the program.
async fn supervisor(this: &Live<'_>, argv: Option<Vec<Value>>) -> Done<Vec<(&'static str, Value)>> {
    let or = |name: &str, other: Value| match this.given_or_none(name) {
        Some(_) => given(name),
        None => other,
    };
    let path = |name: &str, other: Value| match this.given_or_none(name) {
        Some(_) => made(here!("Path"), &[given(name)]),
        None => other,
    };
    let home = made(here!("get_hermes_home"), &NONE);
    let file = Object::name(here!("_REGISTRY_NAME"));
    let file = made("pathlib:PurePath.joinpath", &(&home, "state", file));
    let program = [
        json!(Object::name("sys:executable")),
        "-m".into(),
        "tui_gateway.compute_host".into(),
    ];
    let argv = argv.filter(|argv| !argv.is_empty());
    let at_least = |least: i64, name: &str| {
        made(
            "builtins:max",
            &(least, made("builtins:int", &[given(name)])),
        )
    };
    let sink = match this.given_or_none("rpc_sink") {
        Some(_) => given("rpc_sink"),
        None => json!(this.callback(NO_SINK, json!({}), &["_obj"]).await?),
    };
    let own_home = made("builtins:str", &[home]);
    let new = |class: &str| made(&format!("threading:{class}"), &NONE);
    Ok(vec![
        ("registry_path", path("registry_path", file)),
        ("argv", argv.unwrap_or_else(|| program.to_vec()).into()),
        ("cwd", path("cwd", made(here!("_repo_root"), &NONE))),
        ("env", given("env")),
        ("rpc_sink", sink),
        ("respawn_max", at_least(0, "respawn_max")),
        ("heartbeat_secs", at_least(1, "heartbeat_secs")),
        (
            "expected_build_sha",
            or("expected_build_sha", made(here!("_build_sha"), &NONE)),
        ),
        ("expected_hermes_home", or("expected_hermes_home", own_home)),
        ("_lock", new("RLock")),
        ("_proc", Value::Null),
        ("_hello_event", new("Event")),
        ("_hello", json!({})),
        ("_closing", false.into()),
        ("_stopped_respawning", false.into()),
        ("_restart_times", json!([])),
        ("_pending_turns", json!({})),
        ("_pending_controls", json!({})),
        // The questions that nobody waits for now, although the program still works on them.
        ("_late_control_handlers", json!({})),
        ("_stderr_tail", json!([])),
        ("_last_progress_counter", 0.into()),
    ])
}

/// The first line of the program: which one it is.
fn hello(host: &Live<'_>) -> Value {
    json!({
        "type": "hello", "host_pid": made("os:getpid", &NONE), "boot_id": inside(host, "_boot_id"),
        "build_sha": made(child!("_build_sha"), &NONE), "cwd": made("os:getcwd", &NONE),
        "hermes_home": made("os:environ.get", &["HERMES_HOME", ""]),
    })
}

/// Ends the program in the right way when the system asks for it.
async fn listen(host: &Live<'_>) -> Done<()> {
    let known = json!({"host": host, "shutting_down": new(host, "threading:Event").await?});
    let stop = host.callback(STOP, known, &["_signum", "_frame"]).await?;
    for signal in ["signal:SIGTERM", "signal:SIGINT"] {
        let set = host.other("signal:signal");
        tell(&set, "", (Object::name(signal), &stop)).await?;
    }
    Ok(())
}
