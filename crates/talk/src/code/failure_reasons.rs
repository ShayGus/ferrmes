//! `bots.failure_reasons` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.failure_reasons:delivery_failure_reason`
fn delivery_failure_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let supplied = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "builtins:getattr",
                            Args::new([error.clone(), text("reason"), text("")]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if (equal(world, &supplied, &text("target_busy")).await?)
            || (contains(
                world,
                &world.look_up("bots.failure_reasons:ALL_REASONS").await?,
                &supplied,
            )
            .await?)
        {
            return Ok(supplied.clone());
        }
        call(
            world,
            "bots.failure_reasons:classify_agent_error",
            Args::new([call(world, "builtins:str", Args::new([error.clone()])).await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "bots.failure_reasons:delivery_failure_reason",
    delivery_failure_reason
)];
