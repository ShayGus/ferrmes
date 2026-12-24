//! `hermes_cli.toolset_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.toolset_scope:toolset_allowed_for_platform`
fn toolset_allowed_for_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ts_key = locals.take("ts_key");
        let platform = locals.take("platform");
        let allowed = world
            .call(
                &world
                    .look_up("hermes_cli.toolset_scope:_TOOLSET_PLATFORM_RESTRICTIONS")
                    .await?,
                "get",
                Args::new([ts_key.clone()]),
            )
            .await?;
        Ok(Val::Bool(
            allowed.is_none() || (contains(world, &allowed, &platform).await?),
        ))
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.toolset_scope:toolset_allowed_for_platform",
    toolset_allowed_for_platform
)];
