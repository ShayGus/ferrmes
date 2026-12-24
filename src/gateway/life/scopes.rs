//! The groups of Linux in which the gateway starts its helpers. It is `gateway/systemd_scope.py` of Hermes.
//!
//! systemd puts the programs of a service into one group. When the group needs too much memory, or when the service
//! starts again, all of them end. `systemd-run --user --scope` puts a helper into a group of its own. That needs the
//! systemd of the user, and in a container there often is none.

use std::{
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::objects::{is_on, module};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{integer, is_true, known_repr, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Items},
    },
};

const MODULE: &str = "gateway.systemd_scope";
const USER: &str = "gateway.systemd_scope:os.getuid()";
const IS_LINUX: &str = ":_IS_LINUX";
const MEMORY: &str = "gateway.systemd_scope:_worker_memory_max_bytes";
const MEMORY_LIMIT: &str = "$env:TERMINAL_LOCAL_MEMORY_MAX_MB";
const FOLDER: &str = "gateway.systemd_scope:_default_user_runtime_dir";
const IS_SAFE: &str = "gateway.systemd_scope:_secure_user_runtime_dir";
const ENVIRONMENT: &str = "gateway.systemd_scope:systemd_user_bus_env";
const CACHED: &str = "gateway.systemd_scope:_systemd_scope_cached";
const AVAILABLE: &str = "gateway.systemd_scope:_systemd_run_user_scope_available";
const COMMAND: &str = "gateway.systemd_scope:_systemd_scope_argv";
const IS_GATEWAY: &str = "gateway.systemd_scope:_is_supervised_gateway_process";
const WARN: &str = "gateway.systemd_scope:_warn_scope_degraded_once";
const LOCK: &str = "gateway.systemd_scope:_SYSTEMD_SCOPE_PROBE_LOCK";
const RUN: &str = "gateway.systemd_scope:subprocess.run";
const CLOCK: &str = "gateway.systemd_scope:time.monotonic";
const WHICH: &str = "shutil:which";
const RESULT: &str = "_SYSTEMD_SCOPE_AVAILABLE";
const TIME: &str = "_SYSTEMD_SCOPE_PROBED_AT";
const KEEPS_TEXT: &str = "_SYSTEMD_RUN_NO_EXPAND";
const BUS: &str = "DBUS_SESSION_BUS_ADDRESS";
const RUNTIME: &str = "XDG_RUNTIME_DIR";
const MIB: u64 = 1024 * 1024;
/// A helper gets at least 64 MiB and at most 4 GiB, and 1 GiB if nobody knows how much memory there is.
const LEAST: u64 = 64 * MIB;
const USUAL: u64 = 1024 * MIB;
const MOST: u64 = 4096 * MIB;

pub(super) const RULES: &[Rule] = &[
    flow!(MEMORY, &[MEMORY_LIMIT], |call| async {
        let near = Live::name(call, "gateway.systemd_scope:os.sysconf");
        let mut limits = Vec::new();
        limits.extend(group_limit().filter(|limit| *limit >= LEAST));
        let pages = near.call::<u64>("", ["SC_PHYS_PAGES"]).await;
        let size = near.call::<u64>("", ["SC_PAGE_SIZE"]).await;
        if let (Ok(pages), Ok(size)) = (except(pages)?, except(size)?) {
            limits.push((pages * size / 2).clamp(LEAST, MOST));
        }
        let limit = limits.into_iter().min().unwrap_or(USUAL);
        // The setting of a person can only make it less.
        Ok::<_, HermesError>(own_limit(call).map_or(limit, |own| own.min(limit)))
    }),
    flow!(COMMAND, |call,
                    binary: String,
                    unit_name: String,
                    argv: Items<String>,
                    memory_max: Value| async {
        let near = Live::name(call, MEMORY);
        let module = module(&near, MODULE).await?;
        let mut command: Vec<String> = [&binary, "--user", "--scope", "--quiet"]
            .map(Into::into)
            .into();
        if is_on(&module, KEEPS_TEXT).await? {
            command.push("--expand-environment=no".into());
        }
        command.extend(
            [
                "--unit",
                &unit_name,
                "--collect",
                "--property",
                "MemoryAccounting=yes",
            ]
            .map(Into::into),
        );
        if is_true(&memory_max) {
            let limit: u64 = near.call("", ()).await?;
            command.extend(["--property".into(), format!("MemoryMax={limit}")]);
        }
        command.push("--".into());
        command.extend(argv.0);
        Ok::<_, HermesError>(command)
    }),
    plain!(FOLDER, &[USER], |call| {
        let path = PathBuf::from(format!("/run/user/{}", call.need::<u32>(USER)?));
        HermesPath { path }
    }),
    plain!(IS_SAFE, &[USER], |call, path: HermesPath| {
        let user: u32 = call.need(USER)?;
        let about = fs::symlink_metadata(&path.path);
        about.is_ok_and(|about| {
            path.path.is_absolute()
                && about.is_dir()
                && about.uid() == user
                && about.mode() & 0o022 == 0
        })
    }),
    flow!(ENVIRONMENT, &[IS_LINUX, USER], |call| async {
        let near = Live::name(call, "gateway.systemd_scope:os.environ");
        let given = Live::optional(call, "base_env");
        // These values can have passwords in them, so they stay in Python.
        let all = near
            .other("builtins:dict")
            .part_of("", [given.as_ref().unwrap_or(&near)])
            .await?;
        if call.need::<bool>(IS_LINUX).unwrap_or_default()
            && let Some(user) = call.need(USER)
            && let Some(folder) = folder_of_bus(&all, user).await?
        {
            let bus = format!("unix:path={}", folder.join("bus").display());
            all.put("", RUNTIME, folder).await?;
            all.put("", BUS, bus).await?;
        }
        Ok::<_, HermesError>(all)
    }),
    plain!(
        CACHED,
        &[
            ":_SYSTEMD_SCOPE_AVAILABLE",
            ":_SYSTEMD_SCOPE_PROBED_AT",
            ":_SYSTEMD_SCOPE_PROBE_TTL_SECONDS",
            "gateway.systemd_scope:time.monotonic()",
        ],
        |call| {
            let is_available: Option<bool> = call.need(":_SYSTEMD_SCOPE_AVAILABLE")?;
            let last: f64 = call.need(":_SYSTEMD_SCOPE_PROBED_AT")?;
            let now: f64 = call.need("gateway.systemd_scope:time.monotonic()")?;
            // The systemd of a user can come and go while the gateway runs.
            let is_old = now - last >= call.need::<f64>(":_SYSTEMD_SCOPE_PROBE_TTL_SECONDS")?;
            is_available.filter(|_| !is_old)
        }
    ),
    flow!(AVAILABLE, |call| async {
        let near = Live::name(call, CACHED);
        if let Some(known) = near.call::<Option<bool>>("", ()).await? {
            return Ok(known);
        }
        near.other(LOCK)
            .hold("", async {
                // Another thread can have asked in the meantime.
                if let Some(known) = near.call::<Option<bool>>("", ()).await? {
                    return Ok(known);
                }
                let module = module(&near, MODULE).await?;
                let is_linux = is_on(&module, "_IS_LINUX").await?;
                let is_available = is_linux
                    && match except(try_it(&module).await)? {
                        Ok(works) => works,
                        Err(error) => {
                            let error = error.text();
                            tracing::debug!("systemd-run --user --scope probe error: {error}");
                            false
                        }
                    };
                remember(&module, is_available).await?;
                Ok(is_available)
            })
            .await
    }),
    flow!(IS_GATEWAY, &["$env:_HERMES_GATEWAY"], |call| async {
        let mark: Option<String> = call.need("$env:_HERMES_GATEWAY").unwrap_or_default();
        if mark.as_deref() != Some("1") {
            return Ok(false);
        }
        let near = Live::name(call, "gateway.restart:is_supervised_gateway_launch");
        let look = async {
            if !is_true(&near.call("", ()).await?) {
                return Ok(false);
            }
            // Each program that the gateway starts gets the mark too. Only the gateway has this number.
            let running: Option<i64> = near
                .other("gateway.status:get_running_pid")
                .call_named("", (), json!({"cleanup_stale": false}))
                .await?;
            Ok(running == near.function("gateway.systemd_scope:os.getpid", ()).await?)
        };
        match except(look.await)? {
            Ok(is_gateway) => Ok(is_gateway),
            Err(error) => {
                let error = error.text();
                tracing::debug!("Could not verify supervised gateway process identity: {error}");
                Ok::<_, HermesError>(false)
            }
        }
    }),
    flow!(
        "gateway.systemd_scope:_build_systemd_scope_argv",
        |call, shell_argv: Value, unit_suffix: String, prefix: String, memory_max: Value| async {
            let near = Live::name(call, WHICH);
            let binary: Option<String> = near.call("", ["systemd-run"]).await?;
            let (Some(binary), Ok(command)) =
                (binary, serde_json::from_value::<Items<Value>>(shell_argv))
            else {
                return Ok(near.given("shell_argv"));
            };
            let mut all = vec![binary.into(), format!("{prefix}-{unit_suffix}").into()];
            all.extend(command.0);
            near.other(COMMAND)
                .part_of_named("", all, json!({"memory_max": memory_max}))
                .await
        }
    ),
    flow!(WARN, |call, detail: String, consequence: String| async {
        let told = Live::name(call, "gateway.systemd_scope:_scope_degraded_warned");
        if !told.call::<bool>("__contains__", [&consequence]).await? {
            told.call::<Value>("add", [&consequence]).await?;
            tracing::warn!("{detail}; {consequence}");
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "gateway.systemd_scope:scoped_spawn_lost_user_bus",
        |call| async {
            let given = Live::argument(call, "spawn_env");
            let all = given.other("builtins:dict").part_of("", [&given]).await?;
            all.make("pop", (BUS, ())).await?;
            let again = given.other(ENVIRONMENT).part_of("", [all]).await?;
            if again.call("__contains__", [BUS]).await? {
                return Ok(false);
            }
            given
                .other(LOCK)
                .hold("", async {
                    remember(&module(&given, MODULE).await?, false).await
                })
                .await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.systemd_scope:restart_safe_gateway_child_argv",
        &[IS_LINUX, "$env:INVOCATION_ID", USER],
        |call, require_restart_safe_scope: Value, outlives_parent: Value| async {
            let command = &Live::argument(call, "command");
            let way = Way {
                command,
                is_needed: is_true(&require_restart_safe_scope),
                outlives_parent: is_true(&outlives_parent),
            };
            let is_linux: bool = call.need(IS_LINUX).unwrap_or_default();
            let service: Option<String> = call.need("$env:INVOCATION_ID").unwrap_or_default();
            if !is_linux || service.unwrap_or_default().is_empty() {
                return way.result("in_process", command).await;
            }
            way.find(call.need(USER).unwrap_or_default()).await
        }
    ),
    flow!(
        "gateway.systemd_scope:list_systemd_user_scope_units",
        |call, pattern: String| async {
            let near = Live::name(call, WHICH);
            let Some(binary) = near.call::<Option<String>>("", ["systemctl"]).await? else {
                return Ok(Vec::new());
            };
            let command = [
                &binary,
                "--user",
                "list-units",
                "--type=scope",
                "--all",
                "--plain",
                "--no-legend",
                "--no-pager",
                &pattern,
            ];
            let done = match run(&near, &command, 15).await {
                Err(error) if is_no_program(&near, &error).await? => return Ok(Vec::new()),
                done => done?,
            };
            if done.field::<i64>("returncode").await? != 0 {
                return Ok(Vec::new());
            }
            let text = text(&done, "stdout").await?;
            let units = text
                .lines()
                .filter_map(|line| line.split_whitespace().next());
            let units = units.filter(|unit| {
                unit.rsplit_once('.')
                    .is_some_and(|(_, kind)| kind == "scope")
            });
            Ok::<_, HermesError>(units.map(ToOwned::to_owned).collect())
        }
    ),
    flow!(
        "gateway.systemd_scope:_stop_systemd_unit",
        |call, unit_name: String, no_block: Value| async {
            let near = Live::name(call, WHICH);
            let Some(binary) = near.call::<Option<String>>("", ["systemctl"]).await? else {
                return Ok(false);
            };
            match except(stop(&near, &binary, &unit_name, is_true(&no_block)).await)? {
                Ok(is_stopped) => Ok(is_stopped),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("systemctl --user stop {unit_name} failed: {error}");
                    Ok::<_, HermesError>(false)
                }
            }
        }
    ),
];

/// The memory that the group of this service may use.
fn group_limit() -> Option<u64> {
    let groups = fs::read_to_string("/proc/self/cgroup").ok()?;
    let own = groups.lines().find_map(|line| line.strip_prefix("0::"))?;
    let own = own.trim_start_matches('/');
    let limit = Path::new("/sys/fs/cgroup").join(own).join("memory.max");
    strip(&fs::read_to_string(limit).ok()?).parse().ok()
}

fn own_limit(call: &Call) -> Option<u64> {
    let text: Option<String> = call.need(MEMORY_LIMIT).unwrap_or_default();
    let text = text.as_deref().map(strip).filter(|text| !text.is_empty())?;
    let limit = integer(text).and_then(|limit| u64::try_from(limit).ok()?.checked_mul(MIB));
    let limit = limit.filter(|limit| *limit >= LEAST);
    if limit.is_none() {
        let text = known_repr(&text.into()).unwrap_or_default();
        tracing::warn!(
            "Ignoring invalid TERMINAL_LOCAL_MEMORY_MAX_MB={text}; expected an integer representing at least 64 MiB"
        );
    }
    limit
}

/// The folder in which the systemd of this user listens.
async fn folder_of_bus(environment: &Live<'_>, user: u32) -> Step<Option<PathBuf>> {
    let is_safe = async |folder: &Path| -> Step<bool> {
        let path = folder.to_owned();
        let is_safe: Value = environment.function(IS_SAFE, [HermesPath { path }]).await?;
        Ok(is_true(&is_safe))
    };
    let own: Option<String> = environment.call("get", [RUNTIME]).await?;
    let own = own.filter(|own| !own.is_empty()).map(PathBuf::from);
    let folder = match own {
        Some(own) if is_safe(&own).await? => own,
        _ => {
            let HermesPath { path } = environment.function(FOLDER, ()).await?;
            if !is_safe(&path).await? {
                return Ok(None);
            }
            path
        }
    };
    let bus = fs::symlink_metadata(folder.join("bus"));
    let is_ready = bus.is_ok_and(|bus| bus.file_type().is_socket() && bus.uid() == user);
    Ok(is_ready.then_some(folder))
}

async fn remember(module: &Live<'_>, is_available: bool) -> Step<()> {
    module.set(RESULT, is_available).await?;
    let now: f64 = module.function(CLOCK, ()).await?;
    module.set(TIME, now).await
}

/// Runs a program that does nothing in a group of its own.
async fn try_it(module: &Live<'_>) -> Step<bool> {
    let Some(binary) = module
        .function::<Option<String>>(WHICH, ["systemd-run"])
        .await?
    else {
        return Ok(false);
    };
    let pid: i64 = module
        .function("gateway.systemd_scope:os.getpid", ())
        .await?;
    let mark = uuid::Uuid::new_v4().simple().to_string();
    let unit = format!("hermes-probe-scope-{pid}-{}", &mark[..8]);
    loop {
        let words = (&binary, &unit, "/bin/sh", "-c", "exit 0");
        let command: Vec<String> = module.function(COMMAND, words).await?;
        let done = run(module, &command, 3).await?;
        let code: i64 = done.field("returncode").await?;
        if code == 0 {
            return Ok(true);
        }
        let errors = text(&done, "stderr").await?;
        if is_on(module, KEEPS_TEXT).await? && errors.contains("expand-environment") {
            // systemd before version 254 does not know this option, and does not need it.
            module.set(KEEPS_TEXT, false).await?;
            continue;
        }
        let errors = strip(&errors);
        tracing::debug!("systemd-run --user --scope probe failed (rc={code}): {errors}");
        return Ok(false);
    }
}

/// Runs a program to its end, with the environment for the systemd of this user.
async fn run<'a>(near: &Live<'a>, command: &[impl AsRef<str>], seconds: u32) -> Step<Live<'a>> {
    let command: Vec<_> = command.iter().map(AsRef::as_ref).collect();
    let environment = near.other(ENVIRONMENT).part_of("", ()).await?;
    let about = json!({
        "capture_output": true, "timeout": seconds, "check": false, "env": environment,
        "stdin": near.other("gateway.systemd_scope:subprocess.DEVNULL"),
    });
    near.other(RUN).part_of_named("", [command], about).await
}

/// What a program wrote.
async fn text(done: &Live<'_>, field: &str) -> Step<String> {
    match done.child(field).await? {
        Some(bytes) => bytes.call("decode", ("utf-8", "replace")).await,
        None => Ok(String::new()),
    }
}

/// `except (OSError, subprocess.SubprocessError)`.
async fn is_no_program(near: &Live<'_>, error: &HermesError) -> Step<bool> {
    let classes = ["builtins:OSError", "subprocess:SubprocessError"];
    is_a(near, error, &classes).await
}

/// Ends all programs in a group. A group that is gone already counts too.
async fn stop(near: &Live<'_>, binary: &str, unit: &str, is_quick: bool) -> Step<bool> {
    let mut command = vec![binary, "--user"];
    command.extend(is_quick.then_some("--no-block"));
    command.extend(["stop", unit]);
    let done = run(near, &command, 15).await?;
    let code: i64 = done.field("returncode").await?;
    if code == 0 {
        return Ok(true);
    }
    let errors = text(&done, "stderr").await?;
    let errors = strip(&errors);
    let low = errors.to_lowercase();
    if ["not loaded", "not found", "does not exist"]
        .iter()
        .any(|text| low.contains(text))
    {
        return Ok(true);
    }
    tracing::debug!("systemctl --user stop {unit} exited {code}: {errors}");
    Ok(false)
}

/// How the gateway starts a helper that must live on when the gateway starts again.
struct Way<'a, 'b> {
    command: &'b Live<'a>,
    /// Without a group of its own, the helper must not start.
    is_needed: bool,
    outlives_parent: bool,
}

impl<'a> Way<'a, '_> {
    async fn result(&self, mode: &str, command: &Live<'a>) -> Step<Live<'a>> {
        let result = command.other("gateway.systemd_scope:GatewayChildDispatch");
        result.part_of("", (mode, command)).await
    }

    async fn find(&self, user: u32) -> Step<Live<'a>> {
        let command = self.command;
        let is_gateway = is_true(&command.function(IS_GATEWAY, ()).await?);
        if !is_gateway && !self.outlives_parent {
            return self.result("in_process", command).await;
        }
        if !is_true(&command.function(AVAILABLE, ()).await?) {
            let why = format!(
                "systemd-run --user --scope is unavailable (usually no reachable user D-Bus session at \
                 /run/user/{user}/bus). On a system-level service install, run `sudo loginctl enable-linger \
                 <gateway-user>` and restart the gateway."
            );
            return self.without_a_group(is_gateway, &why).await;
        }
        let suffix: Value = command.given("unit_suffix").field("").await?;
        let scoped = command
            .other("gateway.systemd_scope:_build_systemd_scope_argv")
            .part_of_named("", [command], json!({"unit_suffix": suffix}))
            .await?;
        if scoped.field::<Value>("").await? == command.field::<Value>("").await? {
            let why = "systemd-run disappeared after the availability probe";
            return self.without_a_group(is_gateway, why).await;
        }
        self.result("scoped", &scoped).await
    }

    async fn without_a_group(&self, is_gateway: bool, why: &str) -> Step<Live<'a>> {
        let command = self.command;
        if is_gateway && self.is_needed {
            return Err(HermesError::new(
                "gateway.systemd_scope:RestartSafeScopeUnavailable",
                format!("cannot create restart-safe systemd scope for gateway child: {why}"),
            ));
        }
        let (what, result) = if is_gateway {
            ("managed gateway", command.given("degraded_consequence"))
        } else {
            let result = command.other("gateway.systemd_scope:_UNIT_DEGRADED_CONSEQUENCE");
            ("systemd unit dispatch", result)
        };
        let text = format!("{what}: {why}");
        command
            .other(WARN)
            .call_named::<Value>("", [text], json!({"consequence": result}))
            .await?;
        self.result("degraded", command).await
    }
}
