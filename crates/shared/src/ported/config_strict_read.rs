//! `hermes_cli.config_strict_read` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_strict_read:_strict_read_cache_hit`
fn strict_read_cache_hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_key = locals.take("path_key");
        let cache_key = locals.take("cache_key");
        call(
            world,
            "hermes_cli.config_strict_read:versioned_cache_value",
            Args::new([
                world
                    .look_up("hermes_cli.config_strict_read:_STRICT_READ_CACHE")
                    .await?,
                path_key.clone(),
                cache_key.clone(),
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.config_strict_read:_strict_read_cache_hit",
    strict_read_cache_hit
)];
