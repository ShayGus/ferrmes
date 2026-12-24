//! `cron.jobs_invariants` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_invariants:validate_pause_options`
fn validate_pause_options(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paused = locals.take("paused");
        let paused_reason = locals.take("paused_reason");
        if !(world
            .is_instance(&paused, &world.name("builtins:bool")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("paused must be a boolean.")]),
                )
                .await?,
            )
            .await);
        }
        if !paused_reason.is_none()
            && !(world
                .is_instance(&paused_reason, &world.name("builtins:str")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("paused_reason must be a string.")]),
                )
                .await?,
            )
            .await);
        }
        if !paused_reason.is_none() && !world.is_true(&paused).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("paused_reason requires paused=True.")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_invariants:validate_schedule_knobs`
fn validate_schedule_knobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let timezone = locals.take("timezone");
        let grace_minutes = locals.take("grace_minutes");
        let normalize_grace_minutes = world
            .look_up("cron.jobs_time:normalize_grace_minutes")
            .await?;
        let normalize_timezone = world.look_up("cron.jobs_time:normalize_timezone").await?;
        world
            .call(
                &normalize_timezone,
                "__call__",
                Args::new([timezone.clone()]),
            )
            .await?;
        let minutes = world
            .call(
                &normalize_grace_minutes,
                "__call__",
                Args::new([grace_minutes.clone()]),
            )
            .await?;
        if minutes.is_none() {
            return Ok(Val::None);
        }
        let kind = world
            .call(
                &{
                    let first_1 = schedule.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("kind")]),
            )
            .await?;
        if !equal(world, &kind, &text("cron")).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("grace_minutes only applies to cron schedules (a fixed wall clock that can be missed); this job's schedule kind is ");
shown_2 += &shown(world, &kind, 'r', "").await?;
shown_2.push_str(".");
Val::from(shown_2) }])).await?).await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.jobs_invariants:validate_pause_options",
        validate_pause_options
    ),
    code!(
        "cron.jobs_invariants:validate_schedule_knobs",
        validate_schedule_knobs
    ),
];
