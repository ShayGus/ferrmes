//! `cron.worker_bootstrap` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.worker_bootstrap:finish_worker_boot`
fn finish_worker_boot(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let _hermes_bootstrap = world.look_up("hermes_bootstrap").await?;
        call(
            world,
            "os:environ.pop",
            Args::new([
                world.look_up("cron.worker_bootstrap:WORKER_MARKER").await?,
                Val::None,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.worker_bootstrap:finish_worker_boot",
    finish_worker_boot
)];
