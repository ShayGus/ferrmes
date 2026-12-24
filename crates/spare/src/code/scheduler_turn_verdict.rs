//! `cron.scheduler_turn_verdict` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_turn_verdict:_cron_failure_marker_error`
fn cron_failure_marker_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let lines = world
            .call(
                &{
                    let first_1 = text_.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "splitlines",
                Args::default(),
            )
            .await?;
        if !world.is_true(&lines).await?
            || (!equal(
                world,
                &world
                    .call(
                        &item(world, &lines, &Val::Int(0)).await?,
                        "rstrip",
                        Args::default(),
                    )
                    .await?,
                &world
                    .look_up("cron.scheduler_turn_verdict:CRON_FAILURE_MARKER")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let evidence = world
            .call(
                &world
                    .call(
                        &text("\n"),
                        "join",
                        Args::new([item(
                            world,
                            &lines,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = evidence.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("Cron agent reported failure.")
            }
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_turn_verdict:_cron_failure_marker_error",
    cron_failure_marker_error
)];
