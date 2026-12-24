//! `cron.jobs_error_text` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_error_text:scrub_retained_stamps`
fn scrub_retained_stamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(&job, "get", Args::new([text("last_failure")]))
                    .await?,
                world
                    .call(&job, "get", Args::new([text("last_fire_error")]))
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let retained = thing_2;
            if world
                .is_instance(&retained, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&retained, "get", Args::new([text("detail")]))
                            .await?,
                    )
                    .await?
            {
                put_item(
                    world,
                    &retained,
                    &text("detail"),
                    call(
                        world,
                        "cron.jobs_error_text:sanitize_persisted_error",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &retained, &text("detail")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.jobs_error_text:scrub_retained_stamps",
    scrub_retained_stamps
)];
