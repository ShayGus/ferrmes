//! `cron.unreachable_retry` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.unreachable_retry:retry_enabled`
fn retry_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut cfg = locals.take("cfg");
        if cfg.is_none() {
            let mut done_1 = block(async {
                let load_config = world.look_up("hermes_cli.config:load_config").await?;
                cfg = {
                    let first_2 = world
                        .call(&load_config, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let cron_cfg = world
            .call(
                &{
                    let first_4 = cfg.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("cron")]),
            )
            .await?;
        if !(world
            .is_instance(&cron_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(!matches!(
            world
                .call(&cron_cfg, "get", Args::new([text("retry_unreachable")]))
                .await?,
            Val::Bool(false)
        )))
    })
}

/// `cron.unreachable_retry:_normalize_cause`
fn normalize_cause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cause = locals.take("cause");
        Ok(
            if contains(
                world,
                &world
                    .look_up("cron.unreachable_retry:_RETRY_DELAYS_BY_CAUSE")
                    .await?,
                &cause,
            )
            .await?
            {
                cause.clone()
            } else {
                world
                    .look_up("cron.unreachable_retry:MODEL_UNREACHABLE_CAUSE")
                    .await?
            },
        )
    })
}

/// `cron.unreachable_retry:_retry_cause`
fn retry_cause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("_session_storage_busy")]))
                    .await?,
            )
            .await?
        {
            return world
                .look_up("cron.unreachable_retry:STORAGE_BUSY_CAUSE")
                .await;
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("_model_unreachable")]))
                    .await?,
            )
            .await?
        {
            return world
                .look_up("cron.unreachable_retry:MODEL_UNREACHABLE_CAUSE")
                .await;
        }
        call(
            world,
            "cron.unreachable_retry:_normalize_cause",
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
                    Args::new([text("cause")]),
                )
                .await?]),
        )
        .await
    })
}

/// `cron.unreachable_retry:_retry_delays`
fn retry_delays(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cause = locals.take("cause");
        item(
            world,
            &world
                .look_up("cron.unreachable_retry:_RETRY_DELAYS_BY_CAUSE")
                .await?,
            &call(
                world,
                "cron.unreachable_retry:_normalize_cause",
                Args::new([cause.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `cron.unreachable_retry:_ladder_applies`
fn ladder_applies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok({
            let first_2 = call(
                world,
                "cron.unreachable_retry:is_recurring",
                Args::new([job.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        !equal(
                            world,
                            &world.call(&job, "get", Args::new([text("state")])).await?,
                            &text("paused"),
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "cron.unreachable_retry:retry_enabled",
                            Args::default(),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `cron.unreachable_retry:_ladder_instant`
fn ladder_instant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let natural_next = locals.take("natural_next");
        let now = locals.take("now");
        let cause = locals.take("cause");
        let delays = call(
            world,
            "cron.unreachable_retry:_retry_delays",
            Args::new([if cause.is_none() {
                call(
                    world,
                    "cron.unreachable_retry:_retry_cause",
                    Args::new([job.clone()]),
                )
                .await?
            } else {
                cause.clone()
            }]),
        )
        .await?;
        let attempt = call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = world
                    .call(
                        &{
                            let first_2 = world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([world
                                        .look_up("cron.unreachable_retry:STATE_KEY")
                                        .await?]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("attempt")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if (ordered(
            world,
            &attempt,
            &call(world, "builtins:len", Args::new([delays.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "cron.unreachable_retry:_ladder_applies",
                        Args::new([job.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let instant_at_or_before = world.look_up("cron.jobs:_instant_at_or_before").await?;
        let seconds_after = world.look_up("cron.jobs:_seconds_after").await?;
        let retry_dt = world
            .call(
                &seconds_after,
                "__call__",
                Args::new([now.clone(), item(world, &delays, &attempt).await?]),
            )
            .await?;
        if !natural_next.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &instant_at_or_before,
                            "__call__",
                            Args::new([natural_next.clone(), retry_dt.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        Ok(retry_dt.clone())
    })
}

/// `cron.unreachable_retry:clear_state`
fn clear_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        world
            .call(
                &job,
                "pop",
                Args::new([
                    world.look_up("cron.unreachable_retry:STATE_KEY").await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.unreachable_retry:is_retry_fire`
fn is_retry_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let next_run = locals.take("next_run");
        let state = {
            let first_1 = world
                .call(
                    &job,
                    "get",
                    Args::new([world.look_up("cron.unreachable_retry:STATE_KEY").await?]),
                )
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
                &world.call(&state, "get", Args::new([text("at")])).await?,
                &next_run,
            )
            .await?)
                && (equal(
                    world,
                    &world.call(&state, "get", Args::new([text("expr")])).await?,
                    &world
                        .call(
                            &{
                                let first_2 = world
                                    .call(&job, "get", Args::new([text("schedule")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("expr")]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `cron.unreachable_retry:plan_retry`
fn plan_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut cause = locals.take("cause");
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        cause = call(
            world,
            "cron.unreachable_retry:_normalize_cause",
            Args::new([cause.clone()]),
        )
        .await?;
        let delays = call(
            world,
            "cron.unreachable_retry:_retry_delays",
            Args::new([cause.clone()]),
        )
        .await?;
        let retry_dt = call(
            world,
            "cron.unreachable_retry:_ladder_instant",
            Args::new([
                job.clone(),
                world
                    .call(
                        &parse_aware,
                        "__call__",
                        Args::new([world
                            .call(&job, "get", Args::new([text("next_run_at")]))
                            .await?]),
                    )
                    .await?,
                call(world, "cron.unreachable_retry:_hermes_now", Args::default()).await?,
                cause.clone(),
            ]),
        )
        .await?;
        let attempt = call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = world
                    .call(
                        &{
                            let first_2 = world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([world
                                        .look_up("cron.unreachable_retry:STATE_KEY")
                                        .await?]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("attempt")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if retry_dt.is_none() {
            if (ordered(
                world,
                &attempt,
                &call(world, "builtins:len", Args::new([delays.clone()])).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.unreachable_retry:_ladder_applies",
                            Args::new([job.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                world.call(&world.look_up("cron.unreachable_retry:logger").await?, "warning", Args::new([text("Job '%s': %s after %d automatic re-runs — waiting for the scheduled occurrence at %s"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?, if equal(world, &cause, &world.look_up("cron.unreachable_retry:STORAGE_BUSY_CAUSE").await?).await? { text("session storage still busy") } else { text("model unreachable") }, attempt.clone(), world.call(&job, "get", Args::new([text("next_run_at")])).await?])).await?;
            }
            call(
                world,
                "cron.unreachable_retry:clear_state",
                Args::new([job.clone()]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let delay = item(world, &delays, &attempt).await?;
        let retry_at = world.call(&retry_dt, "isoformat", Args::default()).await?;
        let new_4 = {
            let new_3 = NewDict::default();
            new_3.put(
                text("attempt"),
                op(world, Op::Add, &attempt, &Val::Int(1)).await?,
            );
            new_3.put(text("at"), retry_at.clone());
            new_3.put(
                text("expr"),
                world
                    .call(
                        &item(world, &job, &text("schedule")).await?,
                        "get",
                        Args::new([text("expr")]),
                    )
                    .await?,
            );
            new_3.put(text("cause"), cause.clone());
            new_3.done()
        };
        put_item(
            world,
            &job,
            &world.look_up("cron.unreachable_retry:STATE_KEY").await?,
            new_4,
        )
        .await?;
        put_item(world, &job, &text("next_run_at"), retry_at.clone()).await?;
        if !equal(
            world,
            &world.call(&job, "get", Args::new([text("state")])).await?,
            &text("paused"),
        )
        .await?
        {
            put_item(world, &job, &text("state"), text("scheduled")).await?;
        }
        if equal(
            world,
            &cause,
            &world
                .look_up("cron.unreachable_retry:STORAGE_BUSY_CAUSE")
                .await?,
        )
        .await?
        {
            world.call(&world.look_up("cron.unreachable_retry:logger").await?, "info", Args::new([text("Job '%s': session storage busy before any tool ran — automatic re-run %d/%d in %ds (at %s)"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?, op(world, Op::Add, &attempt, &Val::Int(1)).await?, call(world, "builtins:len", Args::new([delays.clone()])).await?, delay.clone(), retry_at.clone()])).await?;
        } else {
            world.call(&world.look_up("cron.unreachable_retry:logger").await?, "info", Args::new([text("Job '%s': model unreachable with zero API calls — automatic re-run %d/%d in %ds (at %s)"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?, op(world, Op::Add, &attempt, &Val::Int(1)).await?, call(world, "builtins:len", Args::new([delays.clone()])).await?, delay.clone(), retry_at.clone()])).await?;
        }
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.unreachable_retry:retry_enabled", retry_enabled),
    code!("cron.unreachable_retry:_normalize_cause", normalize_cause),
    code!("cron.unreachable_retry:_retry_cause", retry_cause),
    code!("cron.unreachable_retry:_retry_delays", retry_delays),
    code!("cron.unreachable_retry:_ladder_applies", ladder_applies),
    code!("cron.unreachable_retry:_ladder_instant", ladder_instant),
    code!("cron.unreachable_retry:clear_state", clear_state),
    code!("cron.unreachable_retry:is_retry_fire", is_retry_fire),
    code!("cron.unreachable_retry:plan_retry", plan_retry),
];
