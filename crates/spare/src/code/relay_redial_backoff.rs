//! `gateway.relay.redial_backoff` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.relay.redial_backoff:RedialBackoff.window`
fn redial_backoff_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:min",
            Args::new([
                world.get(&this, "max_window_s").await?,
                op(
                    world,
                    Op::Mul,
                    &world.get(&this, "first_window_s").await?,
                    &op(
                        world,
                        Op::Pow,
                        &Val::Int(2),
                        &call(
                            world,
                            "builtins:min",
                            Args::new([
                                world.get(&this, "attempt").await?,
                                world
                                    .look_up("gateway.relay.redial_backoff:_MAX_EXPONENT")
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.relay.redial_backoff:RedialBackoff.window",
    redial_backoff_window
)];
