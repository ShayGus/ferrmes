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
    code!("hermes_cli.update_lock:_windows_lockfile_api", only_windows),
    code!("hermes_cli.update_lock:_windows_toolhelp_api", only_windows),
    code!("hermes_cli.update_lock:new_kill_on_close_job", only_windows),
    code!(
        "hermes_platform.host.facts:_windows_ram_total",
        only_windows
    ),
    code!("pm.filesystem:_AclApi.standard_user_token", only_windows),
];
