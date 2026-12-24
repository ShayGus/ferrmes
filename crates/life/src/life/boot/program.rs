//! The steps of the program, from its first line to its end.

use serde_json::{Value, json};

use super::{
    TO_THREAD, best, give_up, leaves,
    objects::{is_on, method},
    quiet,
};
use crate::{
    commands::{
        loose::split_lines,
        step::{Step, except, is_a},
    },
    life::homes::{AnyPath, as_path},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Truth, Tuple},
    },
};

const RUN: &str = "gateway.run_bootstrap:_start_gateway_runtime";
const SAY_THE_END: &str = "gateway.run:_shutdown_gateway_health_export";
const VERDICT: &str = "gateway.run:_resolve_gateway_exit_verdict";
const STOP_MCP: &str = "gateway.run:_shutdown_mcp_servers_nonblocking";
const PROFILE_HOMES: &str = "_runtime_profile_homes";
const ENVIRON: &str = "gateway.run_bootstrap:os.environ";
/// The words for yes in a variable.
const YES: [&str; 3] = ["true", "1", "yes"];

pub(in crate::life) const RULES: &[Rule] = &[
    // Only the event loop of Windows has this part. A client that goes away early would close the port there.
    flow!(
        "gateway.windows_proactor_accept:install_proactor_accept_guard",
        |call| async {
            let events = Live::argument(call, "loop");
            let class = "gateway.windows_proactor_accept:BaseProactorEventLoop";
            if !events.is_one_of(&[class]).await? {
                return Ok(());
            }
            let Some(part) = events.child("_proactor").await? else {
                return Ok(());
            };
            let Some(accept) = method(&part, "accept").await? else {
                return Ok(());
            };
            let guard = "gateway.windows_proactor_accept:GuardedAccept";
            if !accept.is_one_of(&[guard]).await? {
                let guard = events.other(guard).part_of("", (&events, accept)).await?;
                part.set("accept", guard).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_deferred_state_db_integrity_check",
        |call| async {
            let evidence = Live::argument(call, "evidence");
            let work = "gateway.lifecycle_ledger:run_deferred_integrity_check";
            let limit = "gateway.lifecycle_ledger:STATE_DB_INTEGRITY_DEADLINE_S";
            let named = json!({
                "args": Tuple { items: (&evidence,) }, "kwargs": {"deadline_s": evidence.other(limit)},
                "name": "state-db-integrity-check",
            });
            let work = [evidence.other(work)];
            let thread = evidence.other("agent.memory_provider:spawn_context_thread");
            let thread = thread.part_of_named("", work, named).await?;
            thread.call::<Value>("start", ()).await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_bootstrap:preload_stop_path_modules",
        |call| async {
            let near = Live::name(call, "gateway.run_bootstrap:STOP_PATH_MODULES");
            let names: Items<String> = near.field("").await?;
            for name in names.0 {
                let load = near.other("gateway.run_bootstrap:importlib.import_module");
                let text = format!(
                    "Stop-path module {name} did not import at boot; a stop after an in-place upgrade may read it from \
                 disk"
                );
                quiet(&near, "warning", &text, load.make("", [&name])).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_configure_logging",
        |call, verbosity: Option<i64>| async {
            open_logs(&Live::name(call, "gateway.run:logging"), verbosity).await
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_shutdown_tail",
        |call| async { end(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.run_bootstrap:_reload_config_keeping_multiplex_verdict",
        |call| async {
            let first = Live::argument(call, "first");
            let load = first.other("gateway.config:load_gateway_config");
            let load = load.part_of("", ());
            let settings = if is_on(&first, "multiplex_profiles").await? {
                let AnyPath(home) = first
                    .function("hermes_constants:get_default_hermes_root", ())
                    .await?;
                let scope = first.other("gateway.run:_profile_runtime_scope");
                scope.within("", [as_path(home)], load).await?
            } else {
                load.await?
            };
            // The gateway has its profiles already, and a new decision would not fit to them.
            let is_many: Value = first.field("multiplex_profiles").await?;
            settings.set("multiplex_profiles", is_many).await?;
            if let Some(homes) = first.child(PROFILE_HOMES).await?
                && homes.is_true().await?
            {
                settings.set(PROFILE_HOMES, homes).await?;
            }
            Ok::<_, HermesError>(settings)
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_resolve_terminal_cwd",
        |call| async { choose_folder(&Live::name(call, ENVIRON)).await }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_listener_and_runner",
        |call, idle_exit: Truth| async {
            listen(&Live::argument(call, "runner"), idle_exit.0).await
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_run_runner",
        |call| async { run_runner(&Live::argument(call, "runner")).await }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_early_environment_probe",
        |call| async {
            let near = Live::name(call, "hermes_cli.config:load_config_readonly");
            let probe = async {
                let settings: Value = near.call("", ()).await?;
                let is_wanted = settings["agent"].get("environment_probe");
                if is_wanted.is_none_or(is_true) {
                    let start = "agent.environment_probe:warm_environment_probe_async";
                    near.function::<Value>(start, ()).await?;
                }
                Ok(())
            };
            let text = "early environment probe did not start";
            quiet(&near, "debug", text, probe).await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_bootstrap:_start_gateway_own_process_env",
        |call| async {
            let near = Live::name(call, ENVIRON);
            near.put("", "HERMES_EXEC_ASK", "1").await?;
            // The dashboard would not show its pages with this variable of another program.
            let names: Vec<String> = near.function("builtins:list", [&near]).await?;
            for name in names {
                if name.to_uppercase() == "HERMES_SERVE_HEADLESS" {
                    near.call::<Value>("pop", (name, Value::Null)).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!("gateway.run_bootstrap:start_gateway", |call| async {
        let near = Live::name(call, RUN);
        let has_no_owner: Value = near
            .function("hermes_cli.pool_claim:is_pool_unclaimed", ())
            .await?;
        if is_true(&has_no_owner) {
            let mark = near
                .made_by("hermes_cli.pool_claim:claim_started", ())
                .await?;
            let has_begun = match mark {
                Some(mark) => is_true(&mark.call("exists", ()).await?),
                None => false,
            };
            if has_begun {
                tracing::error!("Incomplete pool claim; retire this slot");
                return Err(give_up(&near, None).await?);
            }
        }
        let args = [
            "config",
            "replace",
            "verbosity",
            "force",
            "idle_exit",
            "sessions_only",
        ];
        // Nobody can answer a question of an installer here.
        near.other("pm.extras:suppress_interactive_install_prompts")
            .within(
                "",
                (),
                near.call::<Value>("", args.map(|name| near.given(name))),
            )
            .await
    }),
    flow!(
        "gateway.run_bootstrap:_boot_platform_baseline",
        |call, config: Value| async {
            if !config.is_null() {
                return Ok(None);
            }
            let near = Live::name(call, TO_THREAD);
            let read = async {
                let home: Value = near
                    .function("hermes_constants:get_process_hermes_home", ())
                    .await?;
                let read = near.other("gateway.run_platform_reconcile:boot_platform_baseline");
                near.make("", (read, home)).await
            };
            let read = quiet(&near, "debug", "boot platform baseline failed", read).await?;
            Ok::<_, HermesError>(read.flatten())
        }
    ),
    flow!(RUN, |call,
                replace: Value,
                verbosity: Value,
                force: Value,
                idle_exit: Truth,
                sessions_only: Value| async {
        let near = Live::name(call, "gateway.run:GatewayRunner");
        let wish = Wish {
            replace,
            verbosity,
            force,
            ends_alone: idle_exit.0,
            only_sessions: sessions_only,
        };
        start(&near, &wish).await
    }),
];

/// How somebody started the gateway.
struct Wish {
    replace: Value,
    verbosity: Value,
    force: Value,
    /// A client started it, so it ends when nobody uses it.
    ends_alone: bool,
    only_sessions: Value,
}

/// Opens the log files, and writes to the terminal too when somebody asked for it.
async fn open_logs(near: &Live<'_>, verbosity: Option<i64>) -> Step<()> {
    let quietly = json!({"quiet": true});
    let sync = near.other("tools.skills_sync:sync_skills");
    except(sync.call_named::<Value>("", (), quietly).await)?.ok();
    let home: Value = near.other("gateway.run:_hermes_home").field("").await?;
    near.other("hermes_logging:setup_logging")
        .call_named::<Value>("", (), json!({"hermes_home": home, "mode": "gateway"}))
        .await?;
    let look = async {
        let look = near.other("hermes_cli.security_audit_startup:log_startup_security_warnings");
        let settings = near.made_by("hermes_cli.config:read_raw_config", ()).await;
        let settings = except(settings)?.unwrap_or(None);
        look.call_named::<Value>("", (), json!({"hermes_home": home, "config": settings}))
            .await
    };
    best("Startup security audit failed (non-fatal)", look).await?;
    let Some(verbosity) = verbosity else {
        return Ok(());
    };
    // The levels WARNING, INFO and DEBUG of the log of Python.
    let level: i64 = match verbosity {
        0 => 30,
        1 => 20,
        _ => 10,
    };
    let place = near.made_by("hermes_logging:_safe_stderr", ()).await?;
    let handler = near.part_of("StreamHandler", [place]).await?;
    handler.call::<Value>("setLevel", [level]).await?;
    let form = near
        .made_by("gateway.run:_gateway_stderr_formatter", ())
        .await?;
    handler.call::<Value>("setFormatter", [form]).await?;
    let root = near.part_of("getLogger", ()).await?;
    root.call::<Value>("addHandler", [handler]).await?;
    if level < root.field::<i64>("level").await? {
        root.call::<Value>("setLevel", [level]).await?;
    }
    Ok(())
}

/// The folder where the tools begin, for a chat app. A client in a terminal has its own folder.
async fn choose_folder(environment: &Live<'_>) -> Step<()> {
    const FOLDER: &str = "TERMINAL_CWD";
    let get = async |name: &str, usual: Option<&str>| {
        let value: Option<String> = environment.call("get", (name, usual)).await?;
        Ok::<_, HermesError>(value)
    };
    let folder = get(FOLDER, Some("")).await?.unwrap_or_default();
    let is_open: bool = environment
        .other("gateway.cwd_placeholder:CWD_PLACEHOLDERS")
        .call("__contains__", [&folder])
        .await?;
    if !folder.is_empty() && !is_open {
        return Ok(());
    }
    let mount = get("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE", Some("false")).await?;
    let mount = mount.unwrap_or_default().to_lowercase();
    let home: AnyPath = environment
        .function("gateway.run_bootstrap:Path.home", ())
        .await?;
    let named = json!({
        "configured_cwd": folder, "terminal_backend": get("TERMINAL_ENV", Some("")).await?,
        "messaging_cwd": get("MESSAGING_CWD", None).await?,
        "docker_mount_cwd_to_workspace": YES.contains(&mount.as_str()),
        "home_fallback": home.0.display().to_string(),
    });
    let folder: Option<String> = environment
        .other("gateway.cwd_placeholder:resolve_placeholder_terminal_cwd")
        .call_named("", (), named)
        .await?;
    match folder {
        Some(folder) => environment.put("", FOLDER, folder).await,
        None => environment
            .call::<Value>("pop", (FOLDER, Value::Null))
            .await
            .map(|_| ()),
    }
}

async fn say_the_end(runner: &Live<'_>) -> Step<()> {
    runner.function::<Value>(SAY_THE_END, [runner]).await?;
    Ok(())
}

/// What the program returns at its end: whether everything was as somebody wished.
async fn verdict(runner: &Live<'_>) -> Step<Value> {
    let by_signal = runner.given("_signal_initiated_shutdown");
    let by_signal: Value = by_signal.value(0).await?;
    runner.function(VERDICT, (runner, by_signal)).await
}

async fn stop_mcp(runner: &Live<'_>) -> Step<()> {
    let settings = runner.child("config").await?;
    let stop = runner.other(STOP_MCP);
    let stop = stop.call_named::<Value>("", (), json!({"config": settings}));
    let text = "MCP shutdown failed; connections may be left open";
    quiet(runner, "warning", text, stop).await?;
    Ok(())
}

/// Opens the port for the clients, and then starts the gateway. Returns the verdict if it ends already.
async fn listen<'a>(
    runner: &Live<'a>,
    ends_alone: bool,
) -> Step<Tuple<(Value, Option<Live<'a>>, Option<Live<'a>>)>> {
    let usual = runner.other("gateway.run_runtime_listener:WEBAPP_ADDRESS_WAIT_SECONDS");
    // The client that started this gateway waits for it, so it has no time for the port of an old one.
    let limit = if ends_alone {
        0.0.into()
    } else {
        usual.field::<Value>("").await?
    };
    let open = runner
        .other("gateway.run_runtime_listener:start_gateway_runtime_api")
        .make_named("", [runner], json!({"address_wait": limit}))
        .await;
    if let Err(error) = open {
        let refusal = "hermes_cli.web_server_boundary:DashboardAuthRefusal";
        if !is_a(runner, &error, &[refusal]).await? {
            return Err(error);
        }
        return Err(refuse(runner, &error).await?);
    }
    let is_over: Value = runner
        .function("gateway.run_common:startup_should_abort", [runner])
        .await?;
    if is_true(&is_over) {
        let end = async {
            runner
                .other("gateway.run_common:abort_startup_if_shutdown_requested")
                .call_named::<Value>("", [runner], json!({"check": false}))
                .await?;
            runner.call::<Value>("wait_for_shutdown", ()).await?;
            verdict(runner).await
        };
        let end = end.await;
        say_the_end(runner).await?;
        return Ok(Tuple {
            items: (end?, None, None),
        });
    }
    let sockets = if ends_alone {
        let load = runner.other("gateway.run_api:preload_session_socket");
        load.later("", ()).await?
    } else {
        None
    };
    let record = runner.made_by("gateway.lifecycle_ledger:record_startup", ());
    let left = best("Lifecycle ledger startup record failed", record).await?;
    let start = runner.function::<Value>(
        "hermes_cli.nous_auth_keepalive:start_nous_auth_keepalive",
        (),
    );
    best("Nous auth keepalive did not start", start).await?;
    for step in [
        "gateway.run:_ensure_windows_gateway_venv_imports",
        "gateway.run_bootstrap:preload_stop_path_modules",
    ] {
        runner.function::<Value>(step, ()).await?;
    }
    let by_signal = runner.given("_signal_initiated_shutdown");
    let run = "gateway.run_bootstrap:_start_gateway_run_runner";
    let end: Value = runner.function(run, (runner, by_signal)).await?;
    Ok(Tuple {
        items: (end, sockets, left.flatten()),
    })
}

/// Ends the program because the settings do not allow this port. The person sees why, also in the log of a service.
async fn refuse(runner: &Live<'_>, error: &HermesError) -> Step<HermesError> {
    let get = runner.other("builtins:getattr");
    let code: Value = get.call("", (error, "exit_status")).await?;
    let text: Value = get.call("", (error, "code")).await?;
    let text = str_of(&text);
    let lines = split_lines(strip(&text));
    let first = lines.first().copied().unwrap_or_default();
    tracing::error!("Gateway exiting {}: {first}", str_of(&code));
    let named = json!({"file": runner.other("sys:stderr"), "flush": true});
    let say = runner.other("builtins:print");
    say.call_named::<Value>("", [&text], named).await?;
    Ok(leaves(code))
}

/// Finds the tools of the MCP servers and starts the gateway. `null`: it runs.
async fn run_runner(runner: &Live<'_>) -> Step<Value> {
    let settings = runner.child("config").await?;
    let find = "gateway.run:_discover_gateway_mcp_tools";
    let find = runner.function::<Value>(find, [settings]);
    quiet(
        runner,
        "debug",
        "MCP tool discovery failed (non-fatal)",
        find,
    )
    .await?;
    let is_started = match runner.call::<Value>("start", ()).await {
        Ok(is_started) => is_true(&is_started),
        Err(error) => {
            say_the_end(runner).await?;
            return Err(error);
        }
    };
    if !is_started {
        say_the_end(runner).await?;
        return Ok(false.into());
    }
    if is_true(&runner.field("should_exit_cleanly").await?) {
        say_the_end(runner).await?;
        let reason: Value = runner.field("exit_reason").await?;
        if is_true(&reason) {
            tracing::error!("Gateway exiting cleanly: {}", str_of(&reason));
        }
        // A service reads this number and decides with it if it starts the gateway again.
        let code: Value = runner.field("exit_code").await?;
        return if code.is_null() {
            Ok(true.into())
        } else {
            Err(leaves(code))
        };
    }
    if !is_true(&runner.field("_running").await?) {
        let end = async {
            runner.call::<Value>("wait_for_shutdown", ()).await?;
            stop_mcp(runner).await?;
            verdict(runner).await
        };
        let end = end.await;
        say_the_end(runner).await?;
        return end;
    }
    Ok(Value::Null)
}

/// The steps after the end of the gateway. The clock can still send an answer, so the event loop works until it ends.
async fn end(runner: &Live<'_>) -> Step<Value> {
    if let Some(server) = runner.given("_control_server").child("").await? {
        let text = "Control socket stop failed (non-fatal)";
        quiet(runner, "debug", text, server.call::<Value>("stop", ())).await?;
    }
    let stop = "hermes_cli.nous_auth_keepalive:stop_nous_auth_keepalive";
    except(runner.function::<Value>(stop, ()).await)?.ok();
    let stop = runner.given("cron_stop");
    stop.call::<Value>("set", ()).await?;
    // The gateway can have another clock now than the one that this function got.
    let ticker_stop = runner.child("_cron_ticker_stop").await?.unwrap_or(stop);
    ticker_stop.call::<Value>("set", ()).await?;
    let get = runner.other("builtins:getattr");
    let own =
        async |field: &str, usual: &str| get.later("", (runner, field, runner.given(usual))).await;
    let provider = own("_cron_provider", "cron_provider").await?;
    runner
        .function::<Value>("gateway.run:_stop_cron_provider", [provider])
        .await?;
    let ticker = own("_cron_thread", "cron_thread").await?;
    let wait = runner.other("gateway.run:_await_thread_exit");
    let limit = runner.other("gateway.run:_CRON_SHUTDOWN_DRAIN_TIMEOUT");
    let limit: f64 = limit.field("").await?;
    let is_over: Value = wait
        .call_named("", [ticker], json!({"timeout": limit}))
        .await?;
    if !is_true(&is_over) {
        tracing::warn!(
            "Cron ticker did not exit within {limit:.0}s of shutdown — an in-flight delivery may have been dropped."
        );
    }
    let limit = runner.other("gateway.run:_HOUSEKEEPING_SHUTDOWN_DRAIN_TIMEOUT");
    let cleaner = [runner.given("housekeeping_thread")];
    wait.call_named::<Value>("", cleaner, json!({"timeout": limit}))
        .await?;
    runner
        .given("_planned_stop_watcher_stop")
        .call::<Value>("set", ())
        .await?;
    runner
        .given("_planned_stop_watcher_thread")
        .call_named::<Value>("join", (), json!({"timeout": 2}))
        .await?;
    stop_mcp(runner).await?;
    verdict(runner).await
}

/// The steps before this program is the gateway of its home. `None`: it is not, and the answer is in `Err` of the pair.
async fn prepare<'a>(near: &Live<'a>, wish: &Wish) -> Step<Result<Ready<'a>, Value>> {
    let step = async |name: &str| near.function::<Value>(name, ()).await;
    for name in [
        "gateway.run_bootstrap:_refuse_profile_run_elsewhere",
        "gateway.run_bootstrap:_start_gateway_own_process_env",
        "hermes_cli.update_proxy_env:restore_user_proxy_env",
        "gateway.run_bootstrap:_start_gateway_resolve_terminal_cwd",
        "hermes_cli.resource_limits:apply_nofile_soft_limit",
        // An update can change the files of the program while it runs.
        "gateway.code_skew:record_boot_fingerprint",
    ] {
        step(name).await?;
    }
    let given = near.given("config").child("").await?;
    let is_given = given.is_some();
    let read = "gateway.run_bootstrap:_boot_platform_baseline";
    let files = near.made_by(read, [&given]).await?;
    let mut settings = if let Some(settings) = given {
        settings
    } else {
        let load = near.other("gateway.run:load_gateway_config_for_runner");
        load.part_of("", ()).await?
    };
    step("gateway.run_bootstrap:exit_on_invalid_api_port").await?;
    step("gateway.run_bootstrap:_start_gateway_early_environment_probe").await?;
    let mut homes: Vec<Value> = Vec::new();
    if is_on(&settings, "multiplex_profiles").await? {
        let find = "gateway.run:_multiplex_profile_homes";
        let Items(found) = near.function(find, [&settings]).await?;
        homes = found;
    }
    if !homes.is_empty() {
        let may = "gateway.run_bootstrap:_launch_home_may_multiplex";
        if !is_true(&near.function(may, [&settings]).await?) {
            return Ok(Err(false.into()));
        }
        if !is_on(&settings, "multiplex_profiles").await? {
            // This gateway serves only its own profile now.
            homes.clear();
            if !is_given {
                settings = reload(near, &settings).await?;
            }
        }
    }
    let attach = "gateway.run:_host_attach_or_none";
    let decision: Value = near.function(attach, (&wish.replace, &wish.force)).await?;
    if !decision.is_null() {
        return Ok(Err(decision));
    }
    let running = step("gateway.status:get_running_pid").await?;
    if !running.is_null() && running != step("gateway.run:os.getpid").await? {
        let replace = "gateway.run_bootstrap:_start_gateway_replace_existing_instance";
        let is_free: Value = near.function(replace, (running, &wish.replace)).await?;
        if !is_true(&is_free) {
            return Ok(Err(false.into()));
        }
    }
    let reserve = "gateway.run_bootstrap:_start_gateway_reserve_profiles";
    if !is_true(&near.function(reserve, [&homes]).await?) {
        return Ok(Err(false.into()));
    }
    if !homes.is_empty() {
        // A profile that comes later must get its lock before the gateway opens its store.
        let homes = Tuple { items: homes };
        settings.set("_runtime_profile_homes", homes).await?;
    }
    let claim = near.other("gateway.run_bootstrap:_start_gateway_claim_pid_file");
    let claim = claim.call_named("", (), json!({"force": wish.force}));
    if !is_true(&claim.await?) {
        step("gateway.status:release_gateway_runtime_lock").await?;
        return Ok(Err(false.into()));
    }
    Ok(Ok(Ready {
        settings,
        is_given,
        files,
    }))
}

/// What the program knows before it makes the gateway.
struct Ready<'a> {
    settings: Live<'a>,
    /// The caller gave the settings, so nobody reads the files again.
    is_given: bool,
    files: Option<Live<'a>>,
}

async fn reload<'a>(near: &Live<'a>, settings: &Live<'a>) -> Step<Live<'a>> {
    let reload = near.other("gateway.run_bootstrap:_reload_config_keeping_multiplex_verdict");
    reload.part_of("", [settings]).await
}

/// What the program must close at its end.
#[derive(Default)]
struct Open<'a> {
    runner: Option<Live<'a>>,
    server: Option<Live<'a>>,
    watcher_stop: Option<Live<'a>>,
}

async fn start(near: &Live<'_>, wish: &Wish) -> Step<Value> {
    let ready = match prepare(near, wish).await? {
        Ok(ready) => ready,
        Err(answer) => return Ok(answer),
    };
    let mut open = Open::default();
    let result = run(near, wish, ready, &mut open).await;
    let end = close(near, &open, result.as_ref().err()).await;
    let stop = async {
        if let Some(stop) = &open.watcher_stop {
            stop.call::<Value>("set", ()).await?;
        }
        if let Some(server) = &open.server {
            server.call::<Value>("stop", ()).await?;
        }
        for step in [
            "gateway.status:remove_pid_file",
            "gateway.status:release_gateway_runtime_lock",
        ] {
            near.function::<Value>(step, ()).await?;
        }
        Ok(())
    };
    let stop: Step<()> = stop.await;
    stop?;
    end?;
    result
}

/// Ends what a broken start left open. An error of this end must not hide the number of the program.
async fn close(near: &Live<'_>, open: &Open<'_>, error: Option<&HermesError>) -> Step<()> {
    let Some(runner) = &open.runner else {
        return Ok(());
    };
    let drain = "gateway.run_runtime:drain_gateway_runtime";
    near.function::<Value>(drain, [runner]).await?;
    if runner.child("_stop_task").await?.is_none() && !is_on(runner, "_running").await? {
        // This is no stop of a gateway that worked, so its marks stay.
        runner.set("_startup_cleanup_only", true).await?;
    }
    if let Err(cause) = except(runner.call::<Value>("stop", ()).await)? {
        let verdict = error.filter(|error| error.is("builtins:SystemExit"));
        let verdict = verdict.cloned().unwrap_or_else(|| leaves(1.into()));
        return Err(verdict.because(&cause));
    }
    Ok(())
}

/// Makes the gateway. The second thing is what the look for missing plugins gave.
async fn make<'a>(
    near: &Live<'a>,
    wish: &Wish,
    ready: Ready<'a>,
    open: &mut Option<Live<'a>>,
) -> Step<(Live<'a>, Live<'a>)> {
    let configure = "gateway.run_bootstrap:_start_gateway_configure_logging";
    near.function::<Value>(configure, [&wish.verbosity]).await?;
    // A chat app can need a plugin that is not here yet. A slow one does not hold the others.
    let recovery = near
        .other("gateway.run_platform_reconcile:recover_plugins_for_start")
        .part_of_named("", (), json!({"skip": wish.only_sessions}))
        .await?;
    let mut settings = ready.settings;
    if is_true(&recovery.value(0).await?) && !ready.is_given {
        settings = reload(near, &settings).await?;
    }
    let pin = near.other("gateway.run_runtime:pin_launch_store");
    let pin = near
        .other("gateway.run:asyncio.to_thread")
        .make("", [pin])
        .await?;
    let runner = near.part_of("", [settings]).await;
    let unpin = "gateway.run_runtime:unpin_launch_store";
    near.function::<Value>(unpin, [pin]).await?;
    let runner = runner?;
    *open = Some(runner.part("").await?);
    let apply = "gateway.run_sessions_only:apply_sessions_only";
    near.function::<Value>(apply, (&runner, &wish.only_sessions))
        .await?;
    let begin = "gateway.run_runtime:initialize_gateway_runtime";
    near.function::<Value>(begin, [&runner]).await?;
    let route = "gateway.run:_enable_multiplex_log_routing";
    near.function::<Value>(route, [runner.child("config").await?])
        .await?;
    // Only the first connection can take a bot from another gateway.
    let takes = is_true(&wish.replace);
    runner
        .set("_platform_lock_takeover_on_start", takes)
        .await?;
    runner.set("_boot_platform_baseline", ready.files).await?;
    Ok((runner, recovery))
}

/// What waits for a stop of the gateway.
struct Watch<'a> {
    /// A list with one thing: whether a signal stopped the gateway. The handler of the signals changes it.
    by_signal: Live<'a>,
    stop: Live<'a>,
    thread: Live<'a>,
}

/// From here on, a signal ends the gateway in the right way.
async fn watch<'a>(
    near: &Live<'a>,
    runner: &Live<'a>,
    open: &mut Option<Live<'a>>,
) -> Step<Watch<'a>> {
    let by_signal = near.other("builtins:list").part_of("", [[false]]).await?;
    let on_stop = near.other("gateway.run_bootstrap:_start_gateway_make_shutdown_signal_handler");
    let on_stop = on_stop.part_of("", (runner, &by_signal)).await?;
    let on_restart = near.other("gateway.run:_start_gateway_make_restart_signal_handler");
    let on_restart = on_restart.part_of("", [runner]).await?;
    let events = near.other("gateway.run:asyncio.get_running_loop");
    let events = events.part_of("", ()).await?;
    // An error of the network in a task must not end the whole gateway.
    let handler = near.other("gateway.run:_gateway_loop_exception_handler");
    events
        .call::<Value>("set_exception_handler", [handler])
        .await?;
    let install = "gateway.run_bootstrap:_start_gateway_install_signal_handlers";
    near.function::<Value>(install, (&events, &on_stop, on_restart))
        .await?;
    // Some systems do not give the signal to the program. Then this thread finds the mark of the stop.
    let stop = near.other("gateway.run:threading.Event");
    let stop = stop.part_of("", ()).await?;
    *open = Some(stop.part("").await?);
    let how = json!({
        "target": near.other("gateway.run:_run_planned_stop_watcher"),
        "args": Tuple { items: (&stop, runner, &events, &on_stop) }, "daemon": true,
        "name": "planned-stop-watcher",
    });
    let thread = near.other("gateway.run:threading.Thread");
    let thread = thread.part_of_named("", (), how).await?;
    thread.call::<Value>("start", ()).await?;
    Ok(Watch {
        by_signal,
        stop,
        thread,
    })
}

/// Makes the gateway, starts it, and waits for its end.
async fn run<'a>(
    near: &Live<'a>,
    wish: &Wish,
    ready: Ready<'a>,
    open: &mut Open<'a>,
) -> Step<Value> {
    let (runner, recovery) = &make(near, wish, ready, &mut open.runner).await?;
    let watch = watch(near, runner, &mut open.watcher_stop).await?;
    let serve = "gateway.run_bootstrap:_start_gateway_start_control_socket";
    open.server = near.made_by(serve, [runner]).await?;
    if open.server.is_none() {
        let text = "gateway session bootstrap control listener unavailable";
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    for step in [
        "gateway.run:_refresh_host_gateway_record",
        "gateway.run:_log_standalone_profiles_at_boot",
    ] {
        near.function::<Value>(step, [runner]).await?;
    }
    let started = near
        .other("gateway.run_bootstrap:_start_gateway_listener_and_runner")
        .part_of_named(
            "",
            (runner, &watch.by_signal),
            json!({"idle_exit": wish.ends_alone}),
        )
        .await?;
    let (verdict, sockets): (Value, _) = (started.value(0).await?, started.item(1).await?);
    let more = "gateway.run_platform_reconcile:start_recovered_platforms";
    near.function::<Value>(more, (runner, recovery.item(1).await?))
        .await?;
    let wait_for_sockets = near.other("gateway.run_api:await_session_socket_preload");
    if !verdict.is_null() {
        wait_for_sockets.make("", [sockets]).await?;
        return Ok(verdict);
    }
    if let Some(left) = started.item(2).await? {
        let look = "gateway.run_bootstrap:_start_deferred_state_db_integrity_check";
        near.function::<Value>(look, [left]).await?;
    }
    let jobs = "gateway.run_bootstrap:_start_gateway_start_cron_and_housekeeping";
    let jobs = near.other(jobs).part_of("", [runner]).await?;
    let work = async {
        wait_for_sockets.make("", [sockets]).await?;
        let publish = "gateway.run_runtime:publish_gateway_runtime_ready";
        near.function::<Value>(publish, [runner]).await?;
        runner.call::<Value>("_start_systemd_watchdog", ()).await?;
        // A client that started the gateway uses only the socket, so the pages can wait for the first question.
        let next = if wish.ends_alone {
            "gateway.run_idle_exit:arm_unmanaged_idle_exit"
        } else {
            "gateway.run_api:warm_gateway_dashboard"
        };
        near.other(next).later("", [runner]).await?;
        let wait = "gateway.run_runtime:wait_gateway_runtime";
        near.function::<Value>(wait, [runner]).await
    };
    let worked = work.await;
    let stopped = runner.call::<Value>("stop", ()).await;
    let tail = near.other("gateway.run_bootstrap:_start_gateway_shutdown_tail");
    let args = (
        runner,
        &open.server,
        jobs.item(0).await?,
        jobs.item(1).await?,
        jobs.item(2).await?,
        jobs.item(3).await?,
        watch.stop,
        watch.thread,
        watch.by_signal,
    );
    let verdict = tail.call::<Value>("", args).await?;
    stopped?;
    worked?;
    Ok(verdict)
}
