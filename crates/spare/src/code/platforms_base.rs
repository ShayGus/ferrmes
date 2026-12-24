//! `gateway.platforms.base` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.platforms.base:BasePlatformAdapter.name`
fn base_platform_adapter_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "platform.value").await?,
                "title",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.platforms.base:BasePlatformAdapter.name",
    base_platform_adapter_name
)];
