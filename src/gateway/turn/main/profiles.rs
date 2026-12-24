//! The work that the gateway does for each profile that it serves: timed jobs, the log, hand-overs of a chat and the
//! servers with more tools.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::tools::{or_log, sleep, tell};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::{Done, except, is_a, must},
    busy::{NONE, made, partial},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
};

const HOMES: &str = "gateway.run:_multiplex_profile_homes";
const SCOPES: &str = "gateway.run:_handoff_watch_scopes";
const SCOPE: &str = "gateway.run:_profile_runtime_scope";
const CLOSE_TOOLS: &str = "gateway.run:_shutdown_mcp_servers_nonblocking.<locals>._do";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(HOMES, |call| async {
        let config = Live::argument(call, "config");
        // After the start these are the profiles that this program reserved.
        let known = config.child("_runtime_profile_homes").await?;
        let homes = known.map_or_else(
            || {
                let find = "hermes_cli.profiles:profiles_to_serve";
                json!({(NEW.as_str()): find, "args": [], "named": {"multiplex": true}})
            },
            |homes| json!(homes),
        );
        Ok(made("builtins:list", &[homes]))
    })
    .keeps(&["config"]),
    flow!("gateway.run:_cron_tick_profile_homes", |call| async {
        let config = Live::argument(call, "config");
        let mut homes = homes_of(&config).await?;
        let active = "hermes_cli.profiles:get_active_profile_name";
        let active: Value = config.function(active, ()).await?;
        let active = Some(active).filter(is_true).unwrap_or_else(|| "default".into());
        if homes.iter().all(|home| home.items.0 != active) {
            // A program with a home of its own can have a profile outside of the known folder.
            let find = "hermes_cli.profiles:get_profile_dir";
            if let Ok(home) = except(config.function(find, [&active]).await)? {
                homes.push(Tuple {
                    items: (active, home),
                });
            }
        }
        Ok(homes)
    })
    .keeps(&["config"]),
    flow!(
        "gateway.run:_cron_profile_gate",
        |call, name: Value, home: Value| async {
            let near = Live::argument(call, "name");
            may_tick(&near, &name, &home).await
        }
    ),
    flow!("gateway.run:_enable_multiplex_log_routing", |call| async {
        let config = Live::argument(call, "config");
        if !config.is_on("multiplex_profiles").await? {
            return Ok(false);
        }
        let work = async {
            let homes = homes_of(&config).await?;
            let homes: Vec<_> = homes.into_iter().map(|home| home.items.1).collect();
            let route = "hermes_logging:enable_profile_log_routing";
            config.function(route, [homes]).await
        };
        let done = or_log(work.await, "could not enable per-profile log routing")?;
        Ok(done.unwrap_or(false))
    })
    .keeps(&["config"]),
    flow!(SCOPES, |call| async {
        let run = Live::argument(call, "runner");
        let mut scopes = vec![main_scope()];
        let work = async {
            let config = run.child("config").await?;
            let Some(config) = config else {
                return Ok(Vec::new());
            };
            if !config.is_on("multiplex_profiles").await? {
                return Ok(Vec::new());
            }
            homes_of(&config).await
        };
        let homes = or_log(
            work.await,
            "Could not resolve multiplex homes for handoff watcher",
        )?;
        let homes = homes.unwrap_or_default().into_iter();
        scopes.extend(homes.filter(|home| {
            let (name, home) = &home.items;
            !home.is_null() && is_true(name) && name != "default"
        }));
        Ok(scopes)
    })
    .keeps(&["runner"]),
    flow!(
        "gateway.run:_resolve_handoff_watch_scopes",
        |call| async {
            let run = Live::argument(call, "runner");
            let config = run.child("config").await?;
            if let Some(config) = config
                && !config.is_on("multiplex_profiles").await?
            {
                return Ok(json!([main_scope()]));
            }
            // The search for the profiles reads folders, so another thread does it.
            let thread = run.method("_run_in_executor_with_context").await?;
            match thread {
                Some(thread) => thread.call("", (Object::name(SCOPES), &run)).await,
                None => run.function(SCOPES, [&run]).await,
            }
        }
    )
    .keeps(&["runner"]),
    flow!("gateway.run:_reclaim_stale", |call| async {
        let run = Live::argument(call, "runner");
        let Some(store) = run.child("persistence").await? else {
            return Ok(());
        };
        let error = "gateway stopped mid-handoff; state reclaimed at startup. Re-run /handoff to try again.";
        let reclaim = "aio.coordination.reclaim_stale_running_handoffs";
        let done = store.call_named::<Value>(reclaim, (), json!({"error": error}));
        let done = or_log(done.await, "Stale-handoff reclaim raised")?.unwrap_or_default();
        let ids: Vec<_> = done.as_array().into_iter().flatten().map(str_of).collect();
        if !ids.is_empty() {
            tracing::warn!(
                "Reclaimed {} handoff(s) stranded in 'running' by a previous gateway: {}",
                ids.len(),
                ids.join(", ")
            );
        }
        Ok(())
    })
    .keeps(&["runner"]),
    flow!(
        "gateway.run:_terminal_scope_cwd",
        |call, default: Value| async {
            const NAME: &str = "TERMINAL_CWD";
            let read = Live::name(call, "terminal_backends.terminal_scope:terminal_env");
            match read.call::<Value>("", (NAME, &default)).await {
                Err(error) if is_a(&read, &error, &["builtins:ImportError"]).await? => {
                    read.function("os:environ.get", (NAME, default)).await
                }
                done => done,
            }
        }
    ),
    flow!(
        "gateway.run:_load_profile_secret_scope",
        |call, profile_home: Value| async {
            let near = Live::argument(call, "profile_home");
            let home = made("pathlib:Path", &[&profile_home]);
            let set = "hermes_constants:set_hermes_home_override";
            let text = made("builtins:str", &[profile_home]);
            let before = must(near.made_by(set, [text]).await?)?;
            let work = async {
                let load = "hermes_cli.env_loader:hydrate_profile_secret_sources";
                near.function::<Value>(load, [&home]).await?;
                let keys = "tui_gateway.launch_profile_policy:owner_secret_scope";
                near.made_by(keys, [&home]).await
            };
            let keys = work.await;
            let reset = "hermes_constants:reset_hermes_home_override";
            near.function::<Value>(reset, [before]).await?;
            keys
        }
    ),
    flow!("gateway.run:_discover_gateway_mcp_tools", |call| async {
        let config = Live::argument(call, "config");
        // Nobody sits at this computer, so no page for a login can open.
        let quiet = Live::name(call, "tools.mcp.auth:suppress_interactive_oauth");
        quiet.within("", (), Box::pin(find_tools(&config))).await
    })
    .keeps(&["config"]),
    flow!(
        "gateway.run:_shutdown_mcp_servers_nonblocking",
        |call, timeout: f64| async {
            let near = Live::name(call, "threading:Thread");
            let mut homes = Vec::new();
            if let Some(config) = Live::optional(call, "config")
                && config.is_on("multiplex_profiles").await?
            {
                homes = homes_of(&config).await?;
            }
            // Each profile gets a part of the time, so that the last step has some too.
            let count = u32::try_from(homes.len() + 1).unwrap_or(u32::MAX);
            let part = (timeout / f64::from(count)).max(1.0);
            let known = json!({"homes": homes, "timeout": part});
            let work = near.callback(CLOSE_TOOLS, known, &[]).await?;
            // The thread begins without the profile of the caller.
            let context = made("contextvars:Context", &NONE);
            let enter = made("builtins:getattr", &(context, "run"));
            let named = json!({
                "target": enter, "args": Tuple { items: (work,) }, "name": "mcp-shutdown", "daemon": true,
            });
            let thread = near.part_of_named("", (), named).await?;
            tell(&thread, "start", ()).await?;
            let wait = near.other("gateway.run:_await_thread_exit");
            let named = json!({"timeout": timeout});
            let is_done: bool = wait.call_named("", [thread], named).await?;
            if !is_done {
                tracing::warn!(
                    "MCP shutdown did not finish within {timeout:.1}s; continuing gateway teardown \
                     (background thread will be reaped at process exit)"
                );
            }
            Ok(is_done)
        }
    )
    .keeps(&["config"]),
    inner!(
        CLOSE_TOOLS,
        |call, homes: Vec<Tuple<(Value, Value)>>, timeout: f64| async {
            let close = Live::name(call, "tools.mcp.runtime:shutdown_mcp_servers");
            for Tuple {
                items: (name, home),
            } in homes
            {
                let scope = close.other(SCOPE);
                let named = json!({"hydrate_secrets": false});
                let own = made("tools.mcp.models:current_registry_scope", &NONE);
                let work = json!({"scope": own, "timeout": timeout});
                let work = close.call_named::<Value>("", (), work);
                let home = made("pathlib:Path", &[home]);
                let done = scope.within_named("", [home], named, work).await;
                if except(done)?.is_err() {
                    tracing::debug!("MCP shutdown raised for profile '{}'", str_of(&name));
                }
            }
            // The last step also ends what no profile owns.
            let scope = "tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed";
            let scope = close.other(scope);
            let work = close.call_named::<Value>("", (), json!({"timeout": timeout}));
            or_log(scope.within("", (), work).await, "MCP shutdown raised").map(drop)
        }
    ),
    flow!(
        "gateway.run:_await_thread_exit",
        |call, timeout: f64, poll: f64| async {
            let Some(thread) = Live::optional(call, "thread") else {
                return Ok(true);
            };
            let start = Instant::now();
            let limit = Duration::try_from_secs_f64(timeout).unwrap_or_default();
            // The messages of a timed job go out in this loop, so it must not stand still.
            while thread.says("is_alive", ()).await? && start.elapsed() < limit {
                sleep(&thread, poll).await?;
            }
            Ok(!thread.says("is_alive", ()).await?)
        }
    )
    .keeps(&["thread"]),
];

/// The place without a profile. It is always the first one.
fn main_scope() -> Tuple<(Value, Value)> {
    Tuple {
        items: (Value::Null, Value::Null),
    }
}

/// The name and the folder of each profile that this gateway serves.
pub(super) async fn homes_of(config: &Live<'_>) -> Done<Vec<Tuple<(Value, Value)>>> {
    config.function(HOMES, [config]).await
}

/// Whether the timed jobs of a profile run here. Another gateway of the profile runs them itself.
async fn may_tick(near: &Live<'_>, name: &Value, home: &Value) -> Done<bool> {
    let home = made("pathlib:Path", &[home]);
    let probe = Object::name("gateway.status:get_running_pid");
    let probe = partial(near, [probe], json!({"cleanup_stale": false})).await?;
    let look = near.other("gateway.status:resolve_gateway_liveness");
    let named = json!({"profile_dir": home, "use_cache": false, "pid_probe": probe});
    let state = match except(look.part_of_named("", (), named).await)? {
        Ok(state) => state,
        Err(error) => {
            let (name, error) = (str_of(name), error.text());
            tracing::debug!("Cron profile gate probe failed for {name} (ticking it): {error}");
            return Ok(true);
        }
    };
    let pid: Value = state.field("pid").await?;
    if !state.is_on("running").await? || pid.is_null() {
        return Ok(true);
    }
    let own: Value = near.function("gateway.run:os.getpid", ()).await?;
    if pid == own {
        return Ok(true);
    }
    // A gateway that only keeps chats runs no timed jobs.
    let only_chats = near.other("gateway.run_sessions_only:owner_is_sessions_only");
    only_chats.says("", (home, pid)).await
}

/// Asks the servers with more tools what they have, for each profile.
async fn find_tools(config: &Live<'_>) -> Done<()> {
    let find = Object::name("tools.mcp.manager:discover_mcp_tools");
    let in_thread = async || {
        let context = made("contextvars:copy_context", &NONE);
        let enter = made("builtins:getattr", &(context, "run"));
        let run = config.other("asyncio:get_running_loop");
        let run = run.part_of("", ()).await?;
        run.call::<Value>("run_in_executor", (Value::Null, enter, &find))
            .await
    };
    if !config.is_on("multiplex_profiles").await? {
        return in_thread().await.map(drop);
    }
    let lease = "tools.mcp.runtime:discovery_pass_lease_seconds";
    let lease: Value = config.function(lease, ()).await?;
    for Tuple {
        items: (name, home),
    } in homes_of(config).await?
    {
        let name = str_of(&name);
        let report = config.other("hermes_startup_watchdog:report_startup_progress");
        let phase = json!({"phase": format!("mcp_discovery:{name}")});
        report.call_named::<Value>("", [&lease], phase).await?;
        let start = Instant::now();
        tracing::info!("MCP tool discovery starting for profile '{name}'");
        let scope = config.other("gateway.run:_async_profile_runtime_scope");
        let home = made("pathlib:Path", &[home]);
        let done = scope.within("", [home], in_thread()).await;
        let seconds = start.elapsed().as_secs_f64();
        if except(done)?.is_ok() {
            tracing::info!("MCP tool discovery finished for profile '{name}' in {seconds:.2}s");
        } else {
            tracing::warn!("MCP tool discovery failed for profile '{name}' after {seconds:.2}s");
        }
    }
    Ok(())
}
