//! `cron.constants` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.constants:is_recurring`
fn is_recurring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(Val::Bool(
            contains(
                world,
                &set(world, vec![text("cron"), text("interval")]).await?,
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(&job, "get", Args::new([text("schedule")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("kind")]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[code!("cron.constants:is_recurring", is_recurring)];
