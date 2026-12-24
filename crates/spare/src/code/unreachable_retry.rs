//! `cron.unreachable_retry` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.unreachable_retry:will_retry`
fn will_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let repeat = {
            let first_1 = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let times = world
            .call(&repeat, "get", Args::new([text("times")]))
            .await?;
        let counted = if world
            .is_true(
                &call(
                    world,
                    "cron.unreachable_retry:is_retry_run",
                    Args::new([job.clone()]),
                )
                .await?,
            )
            .await?
        {
            Val::Int(0)
        } else {
            Val::Int(1)
        };
        if !times.is_none()
            && (ordered(world, &times, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_2 = world
                                .call(&repeat, "get", Args::new([text("completed")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                    &counted,
                )
                .await?,
                &times,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let compute_next_run = world.look_up("cron.jobs:compute_next_run").await?;
        let now = call(world, "cron.unreachable_retry:_hermes_now", Args::default()).await?;
        let natural_next = world
            .call(
                &parse_aware,
                "__call__",
                Args::new([world
                    .call(
                        &compute_next_run,
                        "__call__",
                        Args::new([
                            {
                                let first_3 = world
                                    .call(&job, "get", Args::new([text("schedule")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            world.call(&now, "isoformat", Args::default()).await?,
                        ])
                        .with(
                            "timezone",
                            world
                                .call(&job, "get", Args::new([text("timezone")]))
                                .await?,
                        ),
                    )
                    .await?]),
            )
            .await?;
        if natural_next.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !call(
                world,
                "cron.unreachable_retry:_ladder_instant",
                Args::new([job.clone(), natural_next.clone(), now.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `cron.unreachable_retry:is_retry_run`
fn is_retry_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scheduled_instant = world.look_up("cron.occurrences:scheduled_instant").await?;
        let instant = world
            .call(&job, "get", Args::new([text("_scheduled_instant")]))
            .await?;
        Ok(Val::Bool(
            !instant.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &scheduled_instant,
                            "__call__",
                            Args::new([world
                                .call(
                                    &{
                                        let first_1 = world
                                            .call(
                                                &job,
                                                "get",
                                                Args::new([world
                                                    .look_up("cron.unreachable_retry:STATE_KEY")
                                                    .await?]),
                                            )
                                            .await?;
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("at")]),
                                )
                                .await?]),
                        )
                        .await?,
                    &instant,
                )
                .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.unreachable_retry:will_retry", will_retry),
    code!("cron.unreachable_retry:is_retry_run", is_retry_run),
];
