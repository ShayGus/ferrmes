//! The start and the end of the gateway program, and the settings that go into its environment.

use rustix::fs::OFlags;
use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, set_variable, variable},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    commands::loose::to_text,
    python::{is_true, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Object},
};

use super::tools::{given, or_log, quiet, run_in, set_all, start_as, tell};

macro_rules! run {
    ($name:literal) => {
        concat!("gateway.run:", $name)
    };
}

macro_rules! media {
    ($name:literal) => {
        concat!("gateway.session_ingress_media:", $name)
    };
}

const CURRENT: &str = "gateway.run_turn_prepare:GatewayTurnPrepareMixin._run_still_current_fn.<locals>.\
                       _run_still_current";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway:__getattr__", |call, name: String| async {
        let any = Live::name(call, "gateway:_EXPORTS");
        let module: Option<String> = any.call("get", [&name]).await?;
        let Some(module) = module else {
            let text = format!("module 'gateway' has no attribute '{name}'");
            return Err(HermesError::new("builtins:AttributeError", text));
        };
        let module = made("importlib:import_module", &(module, "gateway"));
        Ok(made("builtins:getattr", &(module, name)))
    }),
    flow!(
        "gateway.agent_cache_pressure:_positive",
        |call, value: Value| async {
            if value.is_null() || value.is_boolean() {
                return Ok(Value::Null);
            }
            let number = match Live::argument(call, "cast").call("", [value]).await {
                Err(error)
                    if ["builtins:TypeError", "builtins:ValueError"].contains(&error.class()) =>
                {
                    return Ok(Value::Null);
                }
                number => number?,
            };
            let is_more = Live::name(call, "operator:gt")
                .call("", (&number, 0))
                .await?;
            Ok::<_, HermesError>(if is_more { number } else { Value::Null })
        }
    ),
    flow!(
        "gateway.session_persistence:_messaging_labels",
        |call| async {
            let any = Live::name(call, "gateway.config:Platform");
            let value = made("operator:attrgetter", &["value"]);
            let own = made("builtins:map", &(value, &any));
            let mut names: Vec<String> = any.function("builtins:list", [own]).await?;
            let more = any.part_of("_scan_bundled_plugin_platforms", ()).await?;
            for place in [0, 1] {
                let part = made("operator:getitem", &(&more, place));
                names.extend(any.function::<Vec<String>>("builtins:list", [part]).await?);
            }
            Ok::<_, HermesError>(made("builtins:frozenset", &[names]))
        }
    ),
    flow!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._run_still_current_fn",
        |call| async {
            let this = Live::argument(call, "self");
            let known = json!({
                "self": &this, "session_key": given("session_key"), "run_generation": given("run_generation"),
            });
            this.callback(CURRENT, known, &[]).await
        }
    ),
    inner!(CURRENT, |call,
                     session_key: Value,
                     run_generation: Value| async {
        if run_generation.is_null() || !is_true(&session_key) {
            return Ok(true.into());
        }
        let this = Live::argument(call, "self");
        this.call::<Value>("_is_session_run_current", (session_key, run_generation))
            .await
    }),
    flow!(
        "gateway.run_turn_setup_guard:PreagentSetupStopped.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            start_as(&this, "builtins:Exception", vec![given("notice")]).await?;
            this.set("notice", given("notice")).await
        }
    ),
    flow!(media!("_CaptureScope.__init__"), |call| async {
        let this = Live::argument(call, "self");
        start_as(&this, "builtins:list", vec![]).await?;
        let rows = [
            ("authority", given("authority")),
            ("all_paths", json!([])),
            ("abandoned", false.into()),
            ("write_started", false.into()),
        ];
        set_all(&this, &rows).await
    }),
    flow!(media!("_CaptureScope.append"), |call| async {
        let this = Live::argument(call, "self");
        this.function::<()>("builtins:list.append", (&this, given("path")))
            .await?;
        tell(&this, "all_paths.append", [given("path")]).await
    }),
    flow!(media!("_open_regular"), |call| async {
        let path = Live::argument(call, "path");
        let wrong = |text| Err(HermesError::new("builtins:ValueError", text));
        if !path.call("is_absolute", ()).await? || path.call("is_symlink", ()).await? {
            return wrong("native media must be a local regular file");
        }
        let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW;
        let file: i64 = path.function("os:open", (&path, flags.bits())).await?;
        let mode = made("operator:attrgetter", &["st_mode"]);
        let mode = made("operator:call", &(mode, made("os:fstat", &[file])));
        if !path.function::<bool>("stat:S_ISREG", [mode]).await? {
            path.function::<()>("os:close", [file]).await?;
            return wrong("native media must be a regular file");
        }
        path.other("os:fdopen").part_of("", (file, "rb")).await
    }),
    flow!(
        run!("_bridge_auxiliary_config_to_env"),
        |call, _auxiliary_cfg: Dictionary| async {
            bridge_tasks(&Live::argument(call, "_auxiliary_cfg"), &_auxiliary_cfg).await
        }
    ),
    flow!(
        run!("_bridge_config_to_env"),
        |call, _cfg: Dictionary| async { bridge(&Live::argument(call, "_cfg"), &_cfg).await }
    ),
    flow!(run!("_ensure_windows_gateway_venv_imports"), |call| async {
        let any = Live::name(call, "sys:path");
        let system: String = any.other("sys:platform").field("").await?;
        if system == "win32" {
            windows(&any).await
        } else {
            Ok(())
        }
    }),
    flow!(run!("main"), |call| async {
        main(&Live::name(call, run!("start_gateway"))).await
    }),
    flow!(
        run!("_exit_after_graceful_shutdown"),
        |call, exit_code: i64| async { exit(&Live::argument(call, "exit_code"), exit_code).await }
    ),
];

/// The models for small extra questions, such as "what is in this picture?".
async fn bridge_tasks(near: &Live<'_>, tasks: &Dictionary) -> Done<()> {
    let mut names = vec!["vision".to_owned(), "approval".to_owned()];
    let plugins = async {
        let find = "hermes_cli.plugins:get_plugin_auxiliary_tasks";
        near.function::<Vec<Dictionary>>(find, ()).await
    };
    // A broken plugin does not stop the start.
    for plugin in quiet(plugins.await)?.unwrap_or_default() {
        let name = to_text(&plugin.value("key"));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    for name in names {
        let Some(task) = tasks.named(&name).and_then(Dictionary::of) else {
            continue;
        };
        let text = |key| strip(&task.named(key).map(to_text).unwrap_or_default()).to_owned();
        let provider = text("provider");
        let provider = if provider == "auto" {
            String::new()
        } else {
            provider
        };
        let rows = [
            ("PROVIDER", provider),
            ("MODEL", text("model")),
            ("BASE_URL", text("base_url")),
            ("API_KEY", text("api_key")),
        ];
        for (end, value) in rows {
            if !value.is_empty() {
                let variable = format!("AUXILIARY_{}_{end}", name.to_uppercase());
                set_variable(near, &variable, Some(&value)).await?;
            }
        }
    }
    Ok(())
}

/// The settings that other parts read from the environment. The file of the settings wins over the `.env` file.
async fn bridge(own: &Live<'_>, config: &Dictionary) -> Done<()> {
    const STEER: &str = "HERMES_GATEWAY_BUSY_STEER_ACK_ENABLED";
    const CONNECT: &str = "HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT";
    let environment = Object::name("os:environ");
    let section = |name: &str| run_in(own, "get", vec![name.into(), json!({})]);
    let part = |name| config.named(name).and_then(Dictionary::of);
    own.function::<Value>(run!("bridge_config_scalars"), (own, &environment))
        .await?;
    if part("terminal").is_some_and(|part| !part.0.is_empty()) {
        let named = json!({
            "target": environment, "raw_terminal": section("terminal"), "default_terminal": {}, "should_override": true,
        });
        own.other(run!("apply_terminal_env"))
            .call_named::<Value>("", (), named)
            .await?;
    }
    if part("auxiliary").is_some_and(|part| !part.0.is_empty()) {
        own.function::<()>(
            run!("_bridge_auxiliary_config_to_env"),
            [section("auxiliary")],
        )
        .await?;
    }
    own.function::<()>(run!("_bridge_max_turns_to_env"), [section("agent")])
        .await?;
    for (name, names) in [
        ("agent", run!("_AGENT_ENV_BRIDGE")),
        ("sessions", run!("_SESSIONS_ENV_BRIDGE")),
        ("display", run!("_DISPLAY_ENV_BRIDGE")),
    ] {
        own.function::<()>(
            run!("_bridge_section_to_env"),
            (section(name), Object::name(names)),
        )
        .await?;
    }
    if let Some(is_on) = part("display")
        .as_ref()
        .and_then(|part| part.named("busy_steer_ack_enabled"))
        && variable(own, STEER).await?.is_none()
    {
        set_variable(own, STEER, Some(&to_text(is_on))).await?;
    }
    if let Some(zone) = config
        .named("timezone")
        .and_then(Value::as_str)
        .filter(|zone| !zone.is_empty())
    {
        set_variable(own, "HERMES_TIMEZONE", Some(strip(zone))).await?;
    }
    if let Some(hides) = part("security")
        .as_ref()
        .and_then(|part| part.some("redact_secrets"))
    {
        set_variable(
            own,
            "HERMES_REDACT_SECRETS",
            Some(&to_text(hides).to_lowercase()),
        )
        .await?;
    }
    let gateway = part("gateway");
    if gateway.is_some() || !config.has("gateway") {
        own.function::<Value>("gateway.media_policy:apply_media_policy_env", [own])
            .await?;
    }
    let gateway = gateway.unwrap_or_default();
    if let Some(seconds) = gateway.some("trust_recent_files_seconds") {
        set_variable(
            own,
            "HERMES_MEDIA_TRUST_RECENT_SECONDS",
            Some(&to_text(seconds)),
        )
        .await?;
    }
    // This one is for an emergency, so the environment wins.
    if let Some(limit) = gateway.named("platform_connect_timeout")
        && variable(own, CONNECT)
            .await?
            .is_none_or(|limit| strip(&limit).is_empty())
    {
        set_variable(own, CONNECT, Some(&to_text(limit))).await?;
    }
    Ok(())
}

/// On Windows, a gateway in the background finds the packages of Hermes here.
async fn windows(path: &Live<'_>) -> Done<()> {
    let root = [made("hermes_cli._startup_fast:project_root_str", &NONE)];
    let root = path.other("pathlib:Path").part_of("", root).await?;
    // The installer of Hermes put the packages of this Python there already.
    if path
        .made_by("pm.environments:committed_venv", [&root])
        .await?
        .is_some()
    {
        return Ok(());
    }
    let mut folders = Vec::new();
    if let Some(active) = variable(path, "VIRTUAL_ENV")
        .await?
        .filter(|active| !active.is_empty())
    {
        folders.push(path.other("pathlib:Path").part_of("", [active]).await?);
    }
    folders.push(root.part_of("joinpath", ["venv"]).await?);
    let mut seen = Vec::new();
    for folder in folders {
        let real = match folder.part_of("resolve", ()).await {
            Err(error) if !error.is_cancel() => folder,
            real => real?,
        };
        let name: String = path.function("builtins:str", [&real]).await?;
        if seen.contains(&name.to_lowercase()) {
            continue;
        }
        seen.push(name.to_lowercase());
        let packages = real.part_of("joinpath", ("Lib", "site-packages")).await?;
        if !packages.call::<bool>("exists", ()).await? {
            continue;
        }
        // Packages for another Python stop this one.
        let found: Value = path
            .function("pm.environments:venv_python_version", [&real])
            .await?;
        let own = made(
            "operator:getitem",
            &(
                Object::name("sys:version_info"),
                made("builtins:slice", &[2]),
            ),
        );
        let own: Value = path.function("builtins:tuple", [own]).await?;
        if found != own {
            let found = if is_true(&found) {
                to_text(&found)
            } else {
                "unknown".to_owned()
            };
            tracing::debug!(
                "Skipping venv overlay {name}: Python {found}, gateway {}",
                to_text(&own)
            );
            continue;
        }
        let project: String = path.function("builtins:str", [&root]).await?;
        let site: String = path.function("builtins:str", [&packages]).await?;
        let mut entries: Vec<Value> = path.field("").await?;
        if !entries.contains(&project.clone().into()) {
            tell(path, "insert", (0, &project)).await?;
        }
        // This also reads the `.pth` files, which some packages for Windows need.
        path.function::<Value>("site:addsitedir", [&site]).await?;
        entries = path.field("").await?;
        if entries.contains(&site.clone().into()) {
            tell(path, "remove", [&site]).await?;
            entries = path.field("").await?;
        }
        let place = usize::from(entries.first() == Some(&project.into()));
        tell(path, "insert", (place, site)).await?;
        return set_variable(path, "VIRTUAL_ENV", Some(&name)).await;
    }
    Ok(())
}

/// The program: the checks, the settings of the command line, the gateway, and the end.
async fn main(start: &Live<'_>) -> Done<()> {
    const MODE: &str = "hermes_cli.gateway_multiplex_mode:log_multiplex_decision";
    start
        .function::<()>(run!("_guard_corrupt_user_config"), ())
        .await?;
    // The names that programs of the agent see.
    for (name, value) in [("AI_AGENT", "hermes-agent"), ("HERMES_AGENT", "true")] {
        if variable(start, name).await?.is_none() {
            set_variable(start, name, Some(value)).await?;
        }
    }
    let steps: [(&str, &[&str]); 5] = [
        ("hermes_cli.resource_limits:apply_malloc_arena_max", &[]),
        ("hermes_cli.process_identity:register_self", &["gateway"]),
        (
            "hermes_cli.process_identity:attach_self_to_kill_on_close_job",
            &[],
        ),
        // A start that hangs ends, and the system starts the gateway again.
        ("hermes_startup_watchdog:arm_startup_watchdog", &[]),
        ("hermes_cli.stdio:configure_windows_stdio", &[]),
    ];
    for (step, args) in steps {
        quiet(start.function::<Value>(step, args).await)?;
    }
    let root = || made("pm.paths:install_root", &NONE);
    let check = start
        .function::<Value>("hermes_cli.venv_sync:check_runtime", [root()])
        .await;
    if let Some(problem) = or_log(check, "pm startup check failed")?.filter(is_true) {
        tracing::warn!("{}", to_text(&problem));
    }
    let update = "hermes_cli.boot_bootstrap:maybe_run_boot_bootstrap";
    or_log(
        start.function::<Value>(update, [root()]).await,
        "boot bootstrap failed",
    )?;

    let parser = json!({"description": "Hermes Gateway - Multi-platform messaging"});
    let parser = start
        .other("argparse:ArgumentParser")
        .part_of_named("", (), parser)
        .await?;
    let file = json!({"help": "Path to gateway config file"});
    parser
        .call_named::<Value>("add_argument", ("--config", "-c"), file)
        .await?;
    let more = json!({"action": "store_true", "help": "Verbose output"});
    parser
        .call_named::<Value>("add_argument", ("--verbose", "-v"), more)
        .await?;
    let args = parser.part_of("parse_args", ()).await?;
    let mut config = None;
    let file: Value = args.field("config").await?;
    if is_true(&file) {
        config = start
            .made_by("gateway.config_loader:load_gateway_config_file", [file])
            .await?;
        let decision = made(
            "hermes_cli.gateway_multiplex_mode:resolve_multiplex_mode",
            &[&config],
        );
        start.function::<()>(MODE, [decision]).await?;
    }
    // The end has a limit of time, also when a thread of a tool hangs.
    let gateway = start.other("gateway.run_exit_backstop:exit_after_teardown");
    let gateway = gateway.later("", (start, config)).await?;
    let code = match start.function::<Value>("asyncio:run", [gateway]).await {
        Ok(is_good) => i64::from(!is_true(&is_good)),
        Err(error) if error.is("builtins:SystemExit") => match error.arg(0) {
            None | Some(Value::Null) => 0,
            Some(code) => code.as_i64().unwrap_or(1),
        },
        Err(error) => return Err(error),
    };
    start
        .function::<()>(run!("_exit_after_graceful_shutdown"), [code])
        .await
}

/// The last steps. Then the program ends at once, because a thread that hangs would hold it.
async fn exit(near: &Live<'_>, code: i64) -> Done<()> {
    for stream in ["sys:stdout", "sys:stderr"] {
        quiet(near.other(stream).call::<Value>("flush", ()).await)?;
    }
    let stop = near.other("terminal_backends.environment_foreground:stop_shell_hook_runs");
    quiet(
        stop.call_named::<Value>("", (), json!({"fence": true}))
            .await,
    )?;
    let release = async {
        near.function::<Value>("gateway.status:remove_pid_file", ())
            .await?;
        near.function::<Value>("gateway.status:release_gateway_runtime_lock", ())
            .await
    };
    quiet(release.await)?;
    // The next start sees from these two that the end was clean.
    let mark = async {
        near.function::<Value>(
            "hermes_cli.observability.shared_metrics_process:stamp_exit",
            ["clean"],
        )
        .await?;
        let mark = near.other("gateway.lifecycle_ledger:mark_exited");
        mark.call_named::<Value>("", [code], json!({"reason": "graceful_shutdown"}))
            .await
    };
    quiet(mark.await)?;
    let flush = "hermes_cli.observability.shared_metrics_process:flush_before_hard_exit";
    quiet(near.function::<Value>(flush, ()).await)?;
    quiet(
        near.function::<Value>("hermes_cli.cpu_profile:write_cpu_profile", ())
            .await,
    )?;
    let logs = near.other("hermes_logging:drain_log_queue");
    quiet(
        logs.call_named::<Value>("", (), json!({"timeout": 1.0}))
            .await,
    )?;
    near.function::<()>("os:_exit", [code]).await
}
