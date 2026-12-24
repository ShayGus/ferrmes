//! `cron.quota_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.quota_hold:hold_active`
fn hold_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        let instant_after = world.look_up("cron.jobs:_instant_after").await?;
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let until = if world
            .is_true(
                &world
                    .call(
                        &job,
                        "get",
                        Args::new([world.look_up("cron.quota_hold:STATE_KEY").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &parse_aware,
                    "__call__",
                    Args::new([world
                        .call(
                            &job,
                            "get",
                            Args::new([world.look_up("cron.quota_hold:STATE_KEY").await?]),
                        )
                        .await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok({
            let first_2 = Val::Bool(!until.is_none());
            if world.is_true(&first_2).await? {
                world
                    .call(
                        &instant_after,
                        "__call__",
                        Args::new([until.clone(), {
                            let first_1 = now.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                call(world, "cron.quota_hold:_hermes_now", Args::default()).await?
                            }
                        }]),
                    )
                    .await?
            } else {
                first_2
            }
        })
    })
}

/// `cron.quota_hold:clear_state`
fn clear_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        world
            .call(
                &job,
                "pop",
                Args::new([world.look_up("cron.quota_hold:STATE_KEY").await?, Val::None]),
            )
            .await?;
        world
            .call(
                &job,
                "pop",
                Args::new([
                    world.look_up("cron.quota_hold:SCHEDULE_EXPR_KEY").await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.quota_hold:is_recovery_fire`
fn is_recovery_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let next_run = locals.take("next_run");
        let schedule = {
            let first_1 = world
                .call(&job, "get", Args::new([text("schedule")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        Ok(Val::Bool(
            (equal(
                world,
                &world
                    .call(&schedule, "get", Args::new([text("kind")]))
                    .await?,
                &text("cron"),
            )
            .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &job,
                            "get",
                            Args::new([world.look_up("cron.quota_hold:STATE_KEY").await?]),
                        )
                        .await?,
                    &next_run,
                )
                .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &job,
                            "get",
                            Args::new([world.look_up("cron.quota_hold:SCHEDULE_EXPR_KEY").await?]),
                        )
                        .await?,
                    &world
                        .call(&schedule, "get", Args::new([text("expr")]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `cron.quota_hold:_window_end`
fn window_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hold_seconds = locals.take("hold_seconds");
        let seconds_after = world.look_up("cron.jobs:_seconds_after").await?;
        world
            .call(
                &seconds_after,
                "__call__",
                Args::new([
                    call(world, "cron.quota_hold:_hermes_now", Args::default()).await?,
                    op(
                        world,
                        Op::Add,
                        &call(world, "builtins:float", Args::new([hold_seconds.clone()])).await?,
                        &world.look_up("cron.quota_hold:HOLD_SLACK_SECONDS").await?,
                    )
                    .await?,
                ]),
            )
            .await
    })
}

/// `cron.quota_hold:_recovery_worthwhile`
fn recovery_worthwhile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let natural_next = locals.take("natural_next");
        let window_end = locals.take("window_end");
        let elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
        let schedule_cadence_seconds = world.look_up("cron.jobs:_schedule_cadence_seconds").await?;
        if world
            .is_true(
                &world
                    .call(
                        &job,
                        "get",
                        Args::new([world.look_up("cron.quota_hold:STATE_KEY").await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let cadence = world
            .call(
                &schedule_cadence_seconds,
                "__call__",
                Args::new([{
                    let first_1 = world
                        .call(&job, "get", Args::new([text("schedule")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([cadence.clone()])).await?;
            if world.is_true(&first_2).await? {
                Val::Bool(
                    ordered(
                        world,
                        &world
                            .call(
                                &elapsed_seconds,
                                "__call__",
                                Args::new([natural_next.clone(), window_end.clone()]),
                            )
                            .await?,
                        &op(world, Op::Div, &cadence, &Val::Int(2)).await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        })
    })
}

/// `cron.quota_hold:plan_hold`
fn plan_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let hold_seconds = locals.take("hold_seconds");
        let recover_consumed_fire = locals.take("recover_consumed_fire");
        let instant_before = world.look_up("cron.jobs:_instant_before").await?;
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let compute_next_run = world.look_up("cron.jobs:compute_next_run").await?;
        let schedule = {
            let first_1 = world
                .call(&job, "get", Args::new([text("schedule")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let kind = world
            .call(&schedule, "get", Args::new([text("kind")]))
            .await?;
        if (!contains(
            world,
            &set(world, vec![text("cron"), text("interval")]).await?,
            &kind,
        )
        .await?)
            || (equal(
                world,
                &world.call(&job, "get", Args::new([text("state")])).await?,
                &text("paused"),
            )
            .await?)
        {
            call(
                world,
                "cron.quota_hold:clear_state",
                Args::new([job.clone()]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let window_end = call(
            world,
            "cron.quota_hold:_window_end",
            Args::new([hold_seconds.clone()]),
        )
        .await?;
        let natural_next = world
            .call(
                &parse_aware,
                "__call__",
                Args::new([world
                    .call(&job, "get", Args::new([text("next_run_at")]))
                    .await?]),
            )
            .await?;
        let blocked = {
            let first_2 = Val::Bool(natural_next.is_none());
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(
                        &instant_before,
                        "__call__",
                        Args::new([natural_next.clone(), window_end.clone()]),
                    )
                    .await?
            }
        };
        let recover = {
            let first_5 = Val::Bool(equal(world, &kind, &text("cron")).await?);
            if world.is_true(&first_5).await? {
                {
                    let first_4 = Val::Bool(!world.is_true(&blocked).await?);
                    if world.is_true(&first_4).await? {
                        {
                            let first_3 = recover_consumed_fire.clone();
                            if world.is_true(&first_3).await? {
                                call(
                                    world,
                                    "cron.quota_hold:_recovery_worthwhile",
                                    Args::new([
                                        job.clone(),
                                        natural_next.clone(),
                                        window_end.clone(),
                                    ]),
                                )
                                .await?
                            } else {
                                first_3
                            }
                        }
                    } else {
                        first_4
                    }
                }
            } else {
                first_5
            }
        };
        if !world.is_true(&blocked).await? && !world.is_true(&recover).await? {
            call(
                world,
                "cron.quota_hold:clear_state",
                Args::new([job.clone()]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let mut parked = Val::None;
        if (equal(world, &kind, &text("cron")).await?)
            && world.is_true(&blocked).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("cron.quota_hold:extra_fire").await?,
                            "queued",
                            Args::new([job.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            parked = {
                let first_6 = world
                    .call(
                        &compute_next_run,
                        "__call__",
                        Args::new([
                            schedule.clone(),
                            world
                                .call(&window_end, "isoformat", Args::default())
                                .await?,
                        ])
                        .with(
                            "timezone",
                            world
                                .call(&job, "get", Args::new([text("timezone")]))
                                .await?,
                        ),
                    )
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    world
                        .call(&window_end, "isoformat", Args::default())
                        .await?
                }
            };
        } else {
            parked = world
                .call(&window_end, "isoformat", Args::default())
                .await?;
        }
        if world.is_true(&recover).await? {
            let new_7 = world
                .call(&schedule, "get", Args::new([text("expr")]))
                .await?;
            put_item(
                world,
                &job,
                &world.look_up("cron.quota_hold:SCHEDULE_EXPR_KEY").await?,
                new_7,
            )
            .await?;
        } else {
            world
                .call(
                    &job,
                    "pop",
                    Args::new([
                        world.look_up("cron.quota_hold:SCHEDULE_EXPR_KEY").await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        world
            .call(
                &world.look_up("cron.quota_hold:extra_fire").await?,
                "reschedule",
                Args::new([job.clone(), parked.clone()]),
            )
            .await?;
        let new_8 = parked.clone();
        put_item(
            world,
            &job,
            &world.look_up("cron.quota_hold:STATE_KEY").await?,
            new_8,
        )
        .await?;
        world.call(&world.look_up("cron.quota_hold:logger").await?, "warning", Args::new([text("Job '%s': provider usage window closed for %.0fs — holding fires until %s instead of failing on every cadence tick"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?, call(world, "builtins:float", Args::new([hold_seconds.clone()])).await?, parked.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.quota_hold:hold_active", hold_active),
    code!("cron.quota_hold:clear_state", clear_state),
    code!("cron.quota_hold:is_recovery_fire", is_recovery_fire),
    code!("cron.quota_hold:_window_end", window_end),
    code!("cron.quota_hold:_recovery_worthwhile", recovery_worthwhile),
    code!("cron.quota_hold:plan_hold", plan_hold),
];
