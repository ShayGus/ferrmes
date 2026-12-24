//! `hermes_cli.setup_hidden_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.setup_hidden_env:is_setup_hidden_env`
fn is_setup_hidden_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &name,
                "endswith",
                Args::new([world
                    .look_up("hermes_cli.setup_hidden_env:SETUP_HIDDEN_ENV_SUFFIXES")
                    .await?]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.setup_hidden_env:is_setup_hidden_env",
    is_setup_hidden_env
)];
