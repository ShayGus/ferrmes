//! `gateway.run_startup` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.run_startup:GatewayStartupMixin._serving_state`
fn gateway_startup_mixin_serving_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world
                .is_true(&world.get(&this, "_startup_parked_platforms").await?)
                .await?
            {
                text("degraded")
            } else {
                text("running")
            },
        )
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.run_startup:GatewayStartupMixin._serving_state",
    gateway_startup_mixin_serving_state
)];
