//! Functions that `test-kit/port.py` cannot write.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway:_service_call`: it finds the function of the service manager by its name.
fn service_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let (backend, verb) = (
            locals.take("backend").to_text(),
            locals.take("verb").to_text(),
        );
        let system = locals.take("system");
        if backend == "windows" {
            let windows = call(world, "hermes_cli.gateway:_gw_windows", Args::default()).await?;
            return world.call(&windows, &verb, Args::default()).await;
        }
        let args = if backend == "launchd" || matches!(system, Val::None) {
            Args::default()
        } else {
            Args::default().with("system", system)
        };
        let manager = if backend == "launchd" {
            "launchd"
        } else {
            "systemd"
        };
        call(world, &format!("hermes_cli.gateway:{manager}_{verb}"), args).await
    })
}

/// The record of a log line, with the session that it is about. `hermes_logging` puts this function into `logging` while it
/// loads, so the store has it from the start, without the function around it.
fn session_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let (args, named) = (locals.take("args"), locals.take("kwargs"));
        let args = Args::default()
            .all(&args, world)
            .await?
            .all_named(&named, world)
            .await?;
        let record = call(world, "logging:LogRecord", args).await?;
        let context = world.look_up("hermes_logging:_session_context").await?;
        let session = Args::new([context, text("session_id"), Val::None]);
        let session = call(world, "builtins:getattr", session).await?;
        let tag = if world.is_true(&session).await? {
            format!(" [{}]", session.to_text())
        } else {
            String::new()
        };
        world.set(&record, "session_tag", tag.into()).await?;
        Ok(record)
    })
}

/// The Python libraries of the chat apps. Crates do their work in this program, so an app is there without its library.
const IN_RUST: [&str; 18] = [
    "Crypto",
    "aiohttp_socks",
    "aiosqlite",
    "asyncpg",
    "base58",
    "discord",
    "google.auth",
    "google.cloud.pubsub_v1",
    "google_auth_httplib2",
    "google_auth_oauthlib.flow",
    "googleapiclient",
    "markdown",
    "mautrix",
    "microsoft_teams.apps",
    "olm",
    "slack_bolt",
    "telegram",
    "unpaddedbase64",
];

/// `pm.extras:_importable`: is this library there?
fn importable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let anchor = locals.take("anchor");
        let name = anchor.to_text();
        if IN_RUST.contains(&name.as_str()) {
            return Ok(true.into());
        }
        match call(world, "importlib.util:find_spec", Args::new([anchor])).await {
            Ok(found) => Ok((!matches!(found, Val::None)).into()),
            Err(error)
                if matches!(
                    error.class(),
                    "builtins:ImportError" | "builtins:ModuleNotFoundError" | "builtins:ValueError"
                ) =>
            {
                Ok(false.into())
            }
            Err(error) => Err(error),
        }
    })
}

/// A function that only Windows has. Python fails in it on another computer too, because `ctypes` has no `windll` there.
fn only_windows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async {
        Err(Error::new(
            "builtins:AttributeError",
            "module 'ctypes' has no attribute 'windll'",
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.gateway:_service_call", service_call),
    code!(
        "hermes_logging:_install_session_record_factory.<locals>._session_record_factory",
        session_record
    ),
    code!("hermes_cli.update_lock:_windows_lockfile_api", only_windows),
    code!("hermes_cli.update_lock:_windows_toolhelp_api", only_windows),
    code!("hermes_cli.update_lock:new_kill_on_close_job", only_windows),
    code!(
        "hermes_platform.host.facts:_windows_ram_total",
        only_windows
    ),
    code!("pm.extras:_importable", importable),
    code!("pm.filesystem:_AclApi.standard_user_token", only_windows),
];
