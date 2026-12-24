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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs_time:_warn_once", warn_once),
    code!("cron.jobs_time:zone_for_job", zone_for_job),
];
