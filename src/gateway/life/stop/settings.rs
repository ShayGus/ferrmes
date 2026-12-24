//! The settings for the end of the gateway, and the small program that starts it again.

use serde_json::{Map, Value, json};

use super::objects::is_on;
use crate::gateway::{
    access::settings::as_float,
    commands::{
        quoting::quote,
        step::{Step, except},
    },
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple},
    },
};

const RESTART_ENVIRONMENT: &str = "gateway.run_shutdown:GatewayShutdownMixin._restart_watcher_env";
const WINDOWS_WATCHER: &str =
    "gateway.run_shutdown:GatewayShutdownMixin._spawn_windows_restart_watcher";
const HAS_HELPER: &str = "_detached_restart_helper_started";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_shutdown:_effective_watchdog_leash",
        |call| async { leash(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._gateway_cfg_section",
        |call, name: String| async {
            let load = Live::name(call, "gateway.run:_load_gateway_config");
            let section = async {
                let settings = load.part_of("", ()).await?;
                if !settings.is_one_of(&["builtins:dict"]).await? {
                    return Ok(None);
                }
                let gateway: Value = settings.call("get", ["gateway"]).await?;
                Ok(gateway.get(&name).cloned())
            };
            let section = except(section.await)?.unwrap_or_default();
            Ok::<_, HermesError>(section.filter(Value::is_object))
        }
    ),
    method!(
        "GatewayShutdownMixin._restart_loop_guard_config",
        |runner| async {
            let settings: Value = runner
                .call("_gateway_cfg_section", ["restart_loop_guard"])
                .await?;
            let limit = async |name: &str, default: &str, must_be_above_zero: bool| {
                // In Python, `true` is a number too.
                let given = match settings.get(name) {
                    Some(Value::Bool(given)) => Some(i64::from(*given)),
                    given => given.and_then(Value::as_i64),
                };
                match given.filter(|given| *given > 0 || !must_be_above_zero) {
                    Some(given) if settings[name].is_boolean() => {
                        Ok::<_, HermesError>(Value::Bool(given == 1))
                    }
                    Some(given) => Ok(given.into()),
                    None => {
                        let default = format!("gateway.restart_loop_guard:{default}");
                        runner.other(&default).field("").await
                    }
                }
            };
            let items = (
                limit("max_restarts", "DEFAULT_MAX_RESTARTS", false).await?,
                limit("window_seconds", "DEFAULT_WINDOW_SECONDS", true).await?,
                limit("max_gap_seconds", "DEFAULT_MAX_GAP_SECONDS", true).await?,
            );
            Ok::<_, HermesError>(Tuple { items })
        }
    ),
    method!(
        "GatewayShutdownMixin._stuck_loop_counts_path",
        |runner| async {
            let home: HermesPath = runner.other("gateway.run:_hermes_home").field("").await?;
            let name: String = runner.field("_STUCK_LOOP_FILE").await?;
            Ok::<_, HermesError>(HermesPath {
                path: home.path.join(name),
            })
        }
    ),
    method!(
        "GatewayShutdownMixin._increment_restart_failure_counts",
        |runner| async {
            let count = "gateway.stuck_loop_counts:increment_restart_failure_counts";
            let path: HermesPath = runner.call("_stuck_loop_counts_path", ()).await?;
            runner
                .function::<Value>(count, (path, runner.given("strikes")))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewayShutdownMixin._suspend_stuck_loop_sessions",
        |runner| async {
            let path: HermesPath = runner.call("_stuck_loop_counts_path", ()).await?;
            let store = runner.child("session_store").await?;
            let most: Value = runner.field("_STUCK_LOOP_THRESHOLD").await?;
            let suspend = "gateway.stuck_loop_counts:suspend_stuck_loop_sessions";
            runner.function::<Value>(suspend, (path, store, most)).await
        }
    ),
    method!(
        "GatewayShutdownMixin._clear_restart_failure_count",
        |runner, session_key: Value| async {
            let path: HermesPath = runner.call("_stuck_loop_counts_path", ()).await?;
            if !path.path.exists() {
                return Ok(());
            }
            // Two chats can end at the same time. One thread reads, changes and writes the file as one step.
            let clear = runner.other("gateway.stuck_loop_counts:clear_restart_failure_count");
            runner
                .function::<Value>(
                    "gateway.run_shutdown:asyncio.to_thread",
                    (clear, path, session_key),
                )
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(RESTART_ENVIRONMENT, |call| async {
        let any = Live::name(call, "hermes_constants:get_hermes_home");
        restart_environment(&any).await
    }),
    method!(
        "GatewayShutdownMixin._launch_detached_restart_command",
        |runner| async { launch(runner).await }
    ),
    method!(
        "GatewayShutdownMixin._await_active_work_before_restart",
        |runner| async {
            let wait = "gateway.restart_when_idle:await_idle";
            runner.function::<Value>(wait, [runner]).await
        }
    ),
    method!(
        "GatewayShutdownMixin.request_restart",
        |runner, detached: Value, via_service: Value| async {
            let how = json!({"detached": detached, "via_service": via_service});
            runner
                .other("gateway.restart_when_idle:request_restart")
                .call_named::<Value>("", [runner], how)
                .await
        }
    ),
    method!(
        "GatewayShutdownMixin._start_systemd_watchdog",
        |runner| async {
            let seconds: Value = runner.field("config.systemd_watchdog_seconds").await?;
            if !is_on(runner, "_running").await?
                || as_float(&seconds).is_none_or(|time| time <= 0.0)
            {
                return Ok(false);
            }
            if runner.child("_systemd_watchdog").await?.is_some() {
                return Ok(true);
            }
            let watchdog = runner
                .other("gateway.systemd_notify:SystemdWatchdog")
                .part_of_named("", (), json!({"config_enabled": true}))
                .await?;
            if !is_true(&watchdog.call("start", ()).await?) {
                return Ok(false);
            }
            runner.set("_systemd_watchdog", &watchdog).await?;
            watchdog
                .call::<Value>("ready", ["Hermes Gateway running"])
                .await?;
            Ok::<_, HermesError>(true)
        }
    ),
    method!(
        "GatewayShutdownMixin._stop_systemd_watchdog",
        |runner| async {
            if let Some(watchdog) = runner.child("_systemd_watchdog").await? {
                runner.set("_systemd_watchdog", ()).await?;
                watchdog.call::<Value>("stop", ()).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

/// The seconds after which the watchdog ends the program, when the end of the gateway hangs.
pub(super) async fn leash(runner: &Live<'_>) -> Step<f64> {
    let drain: Value = runner
        .function(
            "gateway.run_shutdown:effective_stop_drain_timeout",
            [runner],
        )
        .await?;
    leash_for(runner, &drain).await
}

/// The same for this time for the open work.
pub(super) async fn leash_for(runner: &Live<'_>, drain: &Value) -> Step<f64> {
    let delay: Value = runner
        .function(
            "gateway.run_shutdown:resolve_shutdown_watchdog_delay",
            [drain],
        )
        .await?;
    runner
        .function(
            "gateway.run_shutdown:effective_stop_watchdog_delay",
            (runner, delay),
        )
        .await
}

/// Whether this gateway serves more than one profile. The settings alone do not say it, because the start decides it.
async fn has_many_profiles(any: &Live<'_>) -> Step<bool> {
    let is_active: Value = any
        .function("agent.secret_scope:is_multiplex_active", ())
        .await?;
    if is_true(&is_active) {
        return Ok(true);
    }
    let is_published = async {
        let role = any.other("gateway.host_rendezvous:ROLE_GATEWAY");
        let record = any
            .made_by("gateway.host_rendezvous:read_record", [role])
            .await?;
        let Some(record) = record else {
            return Ok(false);
        };
        let own: Value = any.function("gateway.run_shutdown:os.getpid", ()).await?;
        if record.field::<Value>("pid").await? != own {
            return Ok(false);
        }
        let is_alive: Value = any
            .function("gateway.host_rendezvous:record_names_live_owner", [&record])
            .await?;
        Ok(is_true(&is_alive) && record.part("profiles").await?.length().await? > 1)
    };
    if except(is_published.await)?.unwrap_or_default() {
        return Ok(true);
    }
    let is_wanted = async {
        let settings = any
            .other("gateway.config:load_gateway_config")
            .part_of("", ())
            .await?;
        settings.field::<Value>("multiplex_profiles").await
    };
    Ok(except(is_wanted.await)?.is_ok_and(|is_wanted| is_true(&is_wanted)))
}

/// The environment for the program that starts the gateway again. The one of this gateway has settings of its profile
/// and marks that would stop the new one. The keys in it stay in Python.
async fn restart_environment<'a>(home: &Live<'a>) -> Step<Live<'a>> {
    let any = home;
    let home: HermesPath = home.call("", ()).await?;
    let is_default = async {
        let root: HermesPath = any
            .function("hermes_constants:get_default_hermes_root", ())
            .await?;
        let real = |path| crate::gateway::files::resolve(path);
        Ok(real(&home.path) == real(&root.path))
    };
    let is_default = except(is_default.await)?.unwrap_or_default();
    let environment = if is_default || has_many_profiles(any).await? {
        let environment = any
            .other("terminal_backends.local:host_gateway_child_env")
            .part_of("", ())
            .await?;
        let environment = any
            .other("builtins:dict")
            .part_of("", [environment])
            .await?;
        let pin = any.other("terminal_backends.local_env_policy:GATEWAY_PROFILE_PIN_ENV");
        environment.put("", pin, "1").await?;
        environment
    } else {
        any.other("terminal_backends.local:gateway_child_env")
            .part_of("", [home])
            .await?
    };
    let environment = any
        .other("gateway.config_loader:drop_bridged_env")
        .part_of("", [environment])
        .await?;
    // With this mark, `hermes gateway restart` refuses to work.
    environment
        .call::<Value>("pop", ("_HERMES_GATEWAY", ()))
        .await?;
    any.other("gateway.restart_watcher_env:keep_running_checkout_importable")
        .part_of("", [environment])
        .await
}

/// Starts a small program that waits for the end of this gateway and starts it again. `false` means that there is no
/// such program, so the gateway must not stop.
async fn launch(runner: &Live<'_>) -> Step<Value> {
    let command = runner
        .made_by("gateway.run:_resolve_hermes_bin", ())
        .await?;
    let command = match command {
        Some(command) if command.is_true().await? => command,
        _ => {
            tracing::error!("Could not locate hermes binary for detached /restart");
            return Ok(false.into());
        }
    };
    if is_on(runner, HAS_HELPER).await? {
        return Ok(true.into());
    }
    let system: String = runner
        .other("gateway.run_shutdown:sys.platform")
        .field("")
        .await?;
    let is_windows = system == "win32";
    let plan = runner
        .other("gateway.restart_launch:plan_detached_restart")
        .make_named("", [&command], json!({"windows": is_windows}))
        .await?;
    let Some(plan) = plan else {
        tracing::error!(
            "No live Hermes interpreter/checkout is reachable for detached /restart; the gateway will keep running \
             instead of stopping with no helper to restart it"
        );
        return Ok(false.into());
    };
    let pid: Value = runner
        .function("gateway.run_shutdown:os.getpid", ())
        .await?;
    let drain: Option<Value> = runner.known_field("_restart_drain_timeout").await?;
    let drain = drain.as_ref().and_then(as_float).unwrap_or_default();
    let wait = (drain + 5.0).max(5.0);
    if is_windows {
        let launched: Value = runner
            .function(WINDOWS_WATCHER, (command, pid, wait))
            .await?;
        if is_true(&launched) {
            runner.set(HAS_HELPER, true).await?;
        }
        return Ok(launched);
    }
    let words: Vec<String> = runner
        .function("builtins:list", [plan.part("command").await?])
        .await?;
    let words: Vec<String> = words.iter().map(|word| quote(word)).collect();
    let line: String = runner
        .function(
            "gateway.restart_watcher_env:detached_restart_shell",
            (words.join(" "), pid, wait),
        )
        .await?;
    let mut command = vec!["bash".to_owned(), "-lc".to_owned(), line];
    // A program in the group of the gateway would end with it.
    if let Some(setsid) = runner
        .function::<Option<String>>("shutil:which", ["setsid"])
        .await?
    {
        command.insert(0, setsid);
    }
    let nowhere = runner.other("subprocess:DEVNULL");
    let environment = runner.other(RESTART_ENVIRONMENT).part_of("", ()).await?;
    let mut named = Map::new();
    named.insert("stdout".to_owned(), json!(nowhere));
    named.insert("stderr".to_owned(), json!(nowhere));
    named.insert("env".to_owned(), json!(environment));
    named.insert("start_new_session".to_owned(), true.into());
    runner
        .other("subprocess:Popen")
        .make_named("", [command], named.into())
        .await?;
    runner.set(HAS_HELPER, true).await?;
    Ok(true.into())
}
