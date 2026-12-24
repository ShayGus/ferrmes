//! `plugins.platforms.telegram.telegram_live_gates` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_live_gates:refresh_telegram_gates`
fn refresh_telegram_gates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        call(
            world,
            "plugins.platforms.telegram.telegram_live_gates:refresh_live_gate_extra",
            Args::new([
                adapter.clone(),
                world
                    .look_up("plugins.platforms.telegram.telegram_live_gates:_LIVE_GATE_EXTRA_KEYS")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_live_gates:refresh_telegram_gates",
    refresh_telegram_gates
)];
