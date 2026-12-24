//! `plugins.platforms.teams.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.stop`
fn aiohttp_bridge_adapter_stop(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.stop",
    aiohttp_bridge_adapter_stop
)];
