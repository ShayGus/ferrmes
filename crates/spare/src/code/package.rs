//! `pm.package` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.package:Runner.__init__`
fn runner_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let env = locals.take("env");
        world.set(&this, "name", name.clone()).await?;
        world.set(&this, "env", env.clone()).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("pm.package:Runner.__init__", runner_init)];
