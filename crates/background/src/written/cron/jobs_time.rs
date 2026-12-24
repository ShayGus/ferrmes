//! `cron.jobs_time` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_time:_warn_once`
fn warn_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let value = locals.take("value");
        let detail = locals.take("detail");
        let key = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &kind, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &value, 'r', "").await?;
            Val::from(shown_1)
        };
        if contains(world, &world.look_up("cron.jobs_time:_warned").await?, &key).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &world.look_up("cron.jobs_time:_warned").await?,
                "add",
                Args::new([key.clone()]),
            )
            .await?;
        world.call(&world.look_up("cron.jobs_time:logger").await?, "warning", Args::new([text("Job %s %r is invalid (%s); falling back to the profile setting. Fix or clear it with `hermes cron edit`."), kind.clone(), value.clone(), detail.clone()])).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs_time:zone_for_job`
fn zone_for_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_or_timezone = locals.take("job_or_timezone");
        let mut value = Val::None;
        if world
            .is_instance(&job_or_timezone, &world.name("builtins:dict")?)
            .await?
        {
            value = world
                .call(
                    &job_or_timezone,
                    "get",
                    Args::new([world.look_up("cron.jobs_time:TIMEZONE_KEY").await?]),
                )
                .await?;
        } else {
            value = job_or_timezone.clone();
        }
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "cron.jobs_time:ZoneInfo",
                    Args::new([world.call(&value, "strip", Args::default()).await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world
                        .look_up("cron.jobs_time:ZoneInfoNotFoundError")
                        .await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "cron.jobs_time:_warn_once",
                        Args::new([
                            world.look_up("cron.jobs_time:TIMEZONE_KEY").await?,
                            value.clone(),
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_time:prune_inherited_knobs`
fn prune_inherited_knobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if (contains(
            world,
            &record,
            &world.look_up("cron.jobs_time:TIMEZONE_KEY").await?,
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &record,
                            "get",
                            Args::new([world.look_up("cron.jobs_time:TIMEZONE_KEY").await?]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &record,
                    "pop",
                    Args::new([
                        world.look_up("cron.jobs_time:TIMEZONE_KEY").await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        if (contains(
            world,
            &record,
            &world.look_up("cron.jobs_time:GRACE_KEY").await?,
        )
        .await?)
            && (world
                .call(
                    &record,
                    "get",
                    Args::new([world.look_up("cron.jobs_time:GRACE_KEY").await?]),
                )
                .await?
                .is_none())
        {
            world
                .call(
                    &record,
                    "pop",
                    Args::new([world.look_up("cron.jobs_time:GRACE_KEY").await?, Val::None]),
                )
                .await?;
        }
        if (contains(
            world,
            &record,
            &world.look_up("cron.jobs_time:JITTER_KEY").await?,
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &record,
                            "get",
                            Args::new([world.look_up("cron.jobs_time:JITTER_KEY").await?]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &record,
                    "pop",
                    Args::new([world.look_up("cron.jobs_time:JITTER_KEY").await?, Val::None]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_time:oneshot_instant`
fn oneshot_instant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let zone = locals.take("zone");
        let ensure_aware = world.look_up("cron.jobs:_ensure_aware").await?;
        let mut dt = Val::None;
        let mut done_1 = block(async {
            dt = world
                .call(
                    &world.look_up("cron.jobs_time:datetime").await?,
                    "fromisoformat",
                    Args::new([call(world, "builtins:str", Args::new([value.clone()])).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if (world.get(&dt, "tzinfo").await?.is_none()) && !zone.is_none() {
            return world
                .call(&dt, "replace", Args::default().with("tzinfo", zone.clone()))
                .await;
        }
        world
            .call(
                &ensure_aware,
                "__call__",
                Args::new([dt.clone(), zone.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs_time:_warn_once", warn_once),
    code!("cron.jobs_time:zone_for_job", zone_for_job),
    code!(
        "cron.jobs_time:prune_inherited_knobs",
        prune_inherited_knobs
    ),
    code!("cron.jobs_time:oneshot_instant", oneshot_instant),
];
