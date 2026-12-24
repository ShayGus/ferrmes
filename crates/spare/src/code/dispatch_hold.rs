//! `cron.dispatch_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.dispatch_hold:note_dispatching`
fn note_dispatching(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_cron_store = world.look_up("cron.jobs:_current_cron_store").await?;
        world
            .call(
                &world.look_up("cron.dispatch_hold:_hold_since").await?,
                "pop",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .get(
                                &world
                                    .call(&current_cron_store, "__call__", Args::default())
                                    .await?,
                                "cron_dir",
                            )
                            .await?]),
                    )
                    .await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.dispatch_hold:note_dispatching",
    note_dispatching
)];
