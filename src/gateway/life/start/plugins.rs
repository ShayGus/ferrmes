//! The plugins at the start of the gateway, and what the last program left: its programs in the background, the results
//! of its helpers, and its turns.

use serde_json::{Value, json};

use super::{
    CREATE_TASK, TO_THREAD, log, method,
    objects::{is_on, text_of, things},
    quiet,
};
use crate::gateway::{
    commands::step::{Step, except},
    life::homes::{AnyPath, as_path},
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Items},
};

const CLASS: &str = "gateway.run_startup:GatewayStartupMixin";
const SCOPE: &str = "gateway.run:_profile_runtime_scope";
const LEFT_CORE: &str = "gateway.run_startup:recover_left_core_in";
const PROCESSES: &str = "terminal_backends.process_registry:process_registry";
const HOOKS_FAILED: &str = "shell-hook/webhook registration failed at gateway startup";
/// The level `WARNING` of the log of Python.
const WARNING: u8 = 30;

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        LEFT_CORE,
        |call, home: AnyPath, hydrate_secrets: Value| async {
            let near = Live::name(call, SCOPE);
            let home = as_path(home.0);
            let named = json!({"hydrate_secrets": hydrate_secrets});
            let work = async {
                let recover = near.other("hermes_cli.left_core_migration:recover_at_startup");
                let mut names: Vec<Value> = recover
                    .call_named("", (), json!({"gateway_start": true}))
                    .await?;
                let tell = near.other("hermes_cli.left_core_migration:defer_startup_notice");
                let recover = near.other("hermes_cli.catalog_platforms:recover_in");
                let more: Vec<Value> = recover
                    .call_named("", [&home], json!({"report": tell}))
                    .await?;
                names.extend(more);
                Ok(names)
            };
            near.within_named("", [&home], named, work).await
        }
    ),
    flow!(
        "gateway.run_startup:recover_left_core_at_gateway_start",
        |call| async {
            let near = Live::name(call, LEFT_CORE);
            let AnyPath(launch) = near
                .function("hermes_constants:get_hermes_home", ())
                .await?;
            let budget = near.other("hermes_cli.left_core_migration:gateway_start_lock_budget");
            let work = async {
                let named = json!({"hydrate_secrets": false});
                let home = as_path(launch.clone());
                let mut names: Vec<Value> = near.call_named("", [home], named).await?;
                let AnyPath(root) = near
                    .function("hermes_constants:get_default_hermes_root", ())
                    .await?;
                if resolved(&root) != resolved(&launch) {
                    names.extend(near.call::<Vec<Value>>("", [as_path(root)]).await?);
                }
                Ok(names)
            };
            let names = budget.within("", (), work).await?;
            let all = near.other("hermes_cli.left_core_migration:LEFT_CORE");
            let mut moved = Vec::new();
            for feature in things(&all).await? {
                if !is_true(&feature.field("platform").await?) {
                    moved.push(feature.field::<Value>("plugin").await?);
                }
            }
            // Each other plugin has a chat app, and the settings that the gateway read before do not know it.
            Ok::<_, HermesError>(names.iter().any(|name| !moved.contains(name)))
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._start_register_plugins_relay_hooks",
        |call| async {
            let near = Live::name(call, CLASS);
            let find = async {
                // A plugin can still have files that the last program used when somebody removed it.
                for step in [
                    "hermes_cli.plugins_cmd_remove:sweep_pending_plugin_deletes",
                    "hermes_cli.plugins:discover_plugins",
                ] {
                    near.function::<Value>(step, ()).await?;
                }
                Ok(())
            };
            let text = "plugin discovery failed at gateway startup";
            quiet(&near, "warning", text, find).await?;
            let relay = async {
                // This gives the login of the relay, and the adapter needs it.
                near.function::<Value>("gateway.relay:self_provision_relay", ())
                    .await?;
                let is_relay: Value = near
                    .function("gateway.relay:register_relay_adapter", ())
                    .await?;
                if is_true(&is_relay) {
                    let address: Value = near.function("gateway.relay:relay_url", ()).await?;
                    let address = text_of(&near, &address).await?;
                    tracing::info!("relay adapter registered (connector at {address})");
                    near.function::<Value>("gateway.relay:send_relay_policy", ())
                        .await?;
                }
                Ok(())
            };
            let text = "relay adapter registration failed at gateway startup";
            quiet(&near, "warning", text, relay).await?;
            near.call::<Value>("_register_launch_profile_config_hooks", ())
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_relay_provision_retry",
        |runner| async {
            let retry = async {
                let is_open: Value = runner
                    .function("gateway.relay:relay_provision_pending", ())
                    .await?;
                if !is_true(&is_open) {
                    return Ok(());
                }
                let done = runner.part("_on_relay_provisioned").await?;
                let work = runner.other("gateway.relay:retry_self_provision");
                let work = work.later("", [done]).await?;
                let named = json!({"name": "relay-provision-retry"});
                let task = runner
                    .other(CREATE_TASK)
                    .later_named("", [work], named)
                    .await?;
                runner.later("_retain_background_task", [task]).await?;
                Ok(())
            };
            let text = "relay self-provision retry could not start";
            quiet(runner, "warning", text, retry).await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._on_relay_provisioned",
        |runner| async {
            let Some(waiting) = runner.child("_failed_platforms").await? else {
                return Ok(());
            };
            let relay = runner.other("gateway.run_startup:Platform.RELAY");
            // The watcher makes the adapter with the new login. It must not wait for the next time.
            if let Some(about) = waiting.make("get", [relay]).await? {
                about.put("", "next_retry", 0.0).await?;
                about.put("", "retry_now", true).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._register_launch_profile_config_hooks",
        |call| async {
            let near = Live::name(call, CLASS);
            let named = json!({"level": WARNING});
            let register =
                near.call_named::<Value>("_register_config_hooks", [HOOKS_FAILED], named);
            let has_more: Value = near
                .function("agent.secret_scope:is_multiplex_active", ())
                .await?;
            if is_true(&has_more) {
                let home: Value = near
                    .function("hermes_constants:get_process_hermes_home", ())
                    .await?;
                // With more than one profile, a login is only there inside of the scope of its profile.
                near.other(SCOPE).within("", [home], register).await?;
            } else {
                register.await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._register_config_hooks",
        |call, fail_fmt: Value, fail_args: Items<Value>, level: Value| async {
            let near = Live::name(call, CLASS);
            let register = async {
                let settings = near.made_by("hermes_cli.config:load_config", ()).await?;
                // Nobody can answer a question here, so only the settings can allow a hook.
                near.other("agent.shell_hooks:register_from_config")
                    .call_named::<Value>("", [&settings], json!({"accept_hooks": false}))
                    .await?;
                let web = "agent.outbound_webhooks:register_from_config";
                near.function::<Value>(web, [&settings]).await
            };
            if let Err(error) = except(register.await)? {
                let mut args = vec![level, fail_fmt];
                args.extend(fail_args.0);
                near.other("gateway.run_startup:logger.log")
                    .call_named::<Value>("", args, json!({"exc_info": error}))
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._recover_process_checkpoints",
        |runner| async {
            let processes = runner.given("process_registry");
            let count: i64 = processes.call("recover_from_checkpoint", ()).await?;
            let more: i64 = runner
                .call("_recover_secondary_process_checkpoints", [&processes])
                .await?;
            Ok::<_, HermesError>(count + more)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._recover_secondary_process_checkpoints",
        |runner| async {
            let settings = runner.part("config").await?;
            if !is_on(&settings, "multiplex_profiles").await? {
                return Ok(0);
            }
            let processes = runner.given("process_registry");
            let AnyPath(launch) = runner
                .function("hermes_constants:get_hermes_home", ())
                .await?;
            let served = runner
                .other("gateway.run:_multiplex_profile_homes")
                .part_of("", [&settings])
                .await?;
            let mut count = 0;
            for profile in things(&served).await? {
                let AnyPath(home) = profile.value(1).await?;
                if resolved(&home) == resolved(&launch) {
                    continue;
                }
                let recover = processes.call::<i64>("recover_from_checkpoint", ());
                let scope = runner.other(SCOPE);
                let scope = scope.within("", [as_path(home)], recover);
                match except(scope.await)? {
                    Ok(more) => count += more,
                    Err(error) => {
                        let name = profile.value::<Value>(0).await?;
                        let name = crate::gateway::python::repr(&name);
                        let text = format!("Process checkpoint recovery for profile {name} failed");
                        log(runner, "warning", &text, &error).await?;
                    }
                }
            }
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_recover_previous_run",
        |runner| async { recover(runner).await }
    ),
];

/// The place without links, or the place itself when it is not there.
fn resolved(place: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(place).unwrap_or_else(|_| place.to_owned())
}

/// Loads the plugins and the hooks, and takes over what the last program left.
async fn recover(runner: &Live<'_>) -> Step<()> {
    for step in [
        "_start_register_plugins_relay_hooks",
        "_start_relay_provision_retry",
    ] {
        runner.call::<Value>(step, ()).await?;
    }
    let listen = async {
        // A plugin can come later too, and then it must reach the chat apps that already work.
        let plugins = "hermes_cli.plugins:get_plugin_manager";
        let plugins = runner.made_by(plugins, ()).await?;
        runner
            .make("_subscribe_plugin_rewire", [plugins])
            .await
            .map(|_| ())
    };
    let text = "plugin re-wire subscription failed";
    quiet(runner, "warning", text, listen).await?;
    runner.call::<Value>("hooks.discover_and_load", ()).await?;
    let processes = runner.other(PROCESSES);
    // This reads a file of each profile and asks for each program, so another thread does it.
    let work = async {
        let recover = runner.part("_recover_process_checkpoints").await?;
        runner
            .function::<Value>(TO_THREAD, (recover, &processes))
            .await
    };
    match except(work.await)? {
        Ok(count) if is_true(&count) => {
            tracing::info!("Recovered {count} background process(es) from previous run");
        }
        Ok(_) => {}
        Err(error) => tracing::warn!("Process checkpoint recovery: {}", error.text()),
    }
    let restore = async {
        let queue = processes.part("completion_queue").await?;
        let restore = "agent.subagents.background:restore_undelivered_completions";
        runner.function::<Value>(restore, [queue]).await
    };
    if let Err(error) = except(restore.await)? {
        let error = error.text();
        tracing::warn!("Could not restore async delegation completions: {error}");
    }
    let AnyPath(home) = runner.other("gateway.run:_hermes_home").field("").await?;
    let mark = home.join(".clean_shutdown");
    if mark.exists() {
        forget_marks(runner, mark).await?;
    } else {
        let done: Items<i64> = runner.call("_recover_unclean_sessions", ()).await?;
        if let [resumed, ledgered] = done.0[..]
            && resumed + ledgered != 0
        {
            tracing::info!(
                "Recovered {} interrupted turn(s) from previous run ({resumed} to resume, {ledgered} reply(ies) owed \
                 delivery)",
                resumed + ledgered
            );
        }
    }
    // A chat that worked in three restarts one after the other gets a new conversation.
    match except(runner.call("_suspend_stuck_loop_sessions", ()).await)? {
        Ok(Value::Null) => {}
        Ok(count) if is_true(&count) => {
            tracing::warn!("Auto-suspended {count} stuck-loop session(s)");
        }
        Ok(_) => {}
        Err(error) => tracing::debug!("Stuck-loop detection failed: {}", error.text()),
    }
    Ok(())
}

/// The last program ended well, so no turn goes on. Its mark must go, or it would hide a later crash.
async fn forget_marks(runner: &Live<'_>, mark: std::path::PathBuf) -> Step<()> {
    tracing::info!("Previous gateway exited cleanly — skipping session suspension");
    let forget = runner.call::<Value>("_consume_clean_shutdown_marker", [as_path(mark)]);
    match except(forget.await)? {
        Ok(count) if is_true(&count) => {
            tracing::info!("Discarded {count} orphan active-turn marker(s) after clean shutdown");
        }
        Ok(_) => {}
        Err(error) => {
            tracing::error!(
                "Clean-start marker cleanup failed; refusing startup so the clean-exit receipt cannot mask a later \
                 unclean exit: {}",
                error.text()
            );
            let text = "clean-start recovery cleanup failed";
            return Err(HermesError::new("builtins:RuntimeError", text).because(&error));
        }
    }
    Ok(())
}
