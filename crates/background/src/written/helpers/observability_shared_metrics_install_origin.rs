//! `hermes_cli.observability.shared_metrics.install_origin` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics.install_origin:install_origin`
fn install_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let origin = locals.take("origin");
        let token = if world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics.install_origin:_ORIGIN")
                    .await?,
                "get",
                Args::default(),
            )
            .await?
            .is_none()
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.install_origin:_ORIGIN")
                        .await?,
                    "set",
                    Args::new([origin.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            if !token.is_none() {
                world
                    .call(
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics.install_origin:_ORIGIN",
                            )
                            .await?,
                        "reset",
                        Args::new([token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.observability.shared_metrics.install_origin:install_origin",
    install_origin
)];
