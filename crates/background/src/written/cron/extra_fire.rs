//! `cron.extra_fire` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.extra_fire:queued`
fn queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let marker = world
            .call(&job, "get", Args::new([text("manual_run_at")]))
            .await?;
        Ok(Val::Bool(
            !marker.is_none()
                && (equal(
                    world,
                    &marker,
                    &world
                        .call(&job, "get", Args::new([text("next_run_at")]))
                        .await?,
                )
                .await?)
                && (contains(
                    world,
                    &job,
                    &world.look_up("cron.extra_fire:RESTORE_KEY").await?,
                )
                .await?),
        ))
    })
}

/// `cron.extra_fire:restore_target`
fn restore_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(
            if world
                .is_true(&call(world, "cron.extra_fire:queued", Args::new([job.clone()])).await?)
                .await?
            {
                world
                    .call(
                        &job,
                        "get",
                        Args::new([world.look_up("cron.extra_fire:RESTORE_KEY").await?]),
                    )
                    .await?
            } else {
                world
                    .call(&job, "get", Args::new([text("next_run_at")]))
                    .await?
            },
        )
    })
}

/// `cron.extra_fire:_future_slot`
fn future_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let now = locals.take("now");
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let parsed = if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(&parse_aware, "__call__", Args::new([value.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if !parsed.is_none()
                && (ordered(world, &parsed, &now, std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `cron.extra_fire:pending_slot`
fn pending_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        let manual_fire = locals.take("manual_fire");
        let stored = world
            .call(&job, "get", Args::new([text("next_run_at")]))
            .await?;
        if equal(
            world,
            &world
                .call(&job, "get", Args::new([text("manual_run_at")]))
                .await?,
            &stored,
        )
        .await?
        {
            return call(
                world,
                "cron.extra_fire:_future_slot",
                Args::new([
                    world
                        .call(
                            &job,
                            "get",
                            Args::new([world.look_up("cron.extra_fire:RESTORE_KEY").await?]),
                        )
                        .await?,
                    now.clone(),
                ]),
            )
            .await;
        }
        Ok(if world.is_true(&manual_fire).await? {
            call(
                world,
                "cron.extra_fire:_future_slot",
                Args::new([stored.clone(), now.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `cron.extra_fire:is_extra`
fn is_extra(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let claim = world
            .call(&job, "get", Args::new([text("fire_claim")]))
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&claim, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &claim,
                            "get",
                            Args::new([world.look_up("cron.extra_fire:_CLAIM_KEY").await?]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `cron.extra_fire:held_markers`
fn held_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(
            if world
                .is_true(&call(world, "cron.extra_fire:queued", Args::new([job.clone()])).await?)
                .await?
            {
                {
                    let new_1 = NewDict::default();
                    let mut each_2 =
                        Each::of(world, &world.look_up("cron.extra_fire:_MARKERS").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let key = thing_3;
                        if !(contains(world, &job, &key).await?) {
                            continue;
                        }
                        new_1.put(key.clone(), item(world, &job, &key).await?);
                    }
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `cron.extra_fire:reschedule`
fn reschedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let at = locals.take("at");
        if world
            .is_true(&call(world, "cron.extra_fire:queued", Args::new([job.clone()])).await?)
            .await?
        {
            put_item(world, &job, &text("manual_run_at"), at.clone()).await?;
        }
        put_item(world, &job, &text("next_run_at"), at.clone()).await?;
        Ok(Val::None)
    })
}

/// `cron.extra_fire:settle`
fn settle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        let compute_next_run = world.look_up("cron.jobs:compute_next_run").await?;
        if world
            .is_true(&call(world, "cron.extra_fire:queued", Args::new([job.clone()])).await?)
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "cron.extra_fire:_future_slot",
                        Args::new([
                            world
                                .call(&job, "get", Args::new([text("next_run_at")]))
                                .await?,
                            world
                                .call(
                                    &world.look_up("cron.extra_fire:datetime").await?,
                                    "fromisoformat",
                                    Args::new([now.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &job,
                            "get",
                            Args::new([text("schedule"), NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("kind")]),
                )
                .await?,
            &text("once"),
        )
        .await?
        {
            put_item(world, &job, &text("next_run_at"), now.clone()).await?;
        } else {
            put_item(world, &job, &text("next_run_at"), {
                let first_1 = world
                    .call(
                        &compute_next_run,
                        "__call__",
                        Args::new([item(world, &job, &text("schedule")).await?, now.clone()]).with(
                            "timezone",
                            world
                                .call(&job, "get", Args::new([text("timezone")]))
                                .await?,
                        ),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(&job, "get", Args::new([text("next_run_at")]))
                        .await?
                }
            })
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.extra_fire:queued", queued),
    code!("cron.extra_fire:restore_target", restore_target),
    code!("cron.extra_fire:_future_slot", future_slot),
    code!("cron.extra_fire:pending_slot", pending_slot),
    code!("cron.extra_fire:is_extra", is_extra),
    code!("cron.extra_fire:held_markers", held_markers),
    code!("cron.extra_fire:reschedule", reschedule),
    code!("cron.extra_fire:settle", settle),
];
