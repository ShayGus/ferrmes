//! `cron.jobs_time` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_time:normalize_timezone`
fn normalize_timezone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str(
                            "timezone must be an IANA name such as 'Asia/Hong_Kong', not ",
                        );
                        shown_1 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([value.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(".");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let name = world.call(&value, "strip", Args::default()).await?;
        if !world.is_true(&name).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &call(world, "cron.jobs_time:ZoneInfo", Args::new([name.clone()])).await?,
                        "key",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world
                        .look_up("cron.jobs_time:ZoneInfoNotFoundError")
                        .await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
return Err(raised_from(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Unknown timezone ");
shown_4 += &shown(world, &name, 'r', "").await?;
shown_4.push_str(". Use an IANA key from `zoneinfo.available_timezones()`, e.g. 'Asia/Hong_Kong'.");
Val::from(shown_4) }])).await?, &exc).await);
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_time:normalize_grace_minutes`
fn normalize_grace_minutes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("grace_minutes must be a whole number of minutes (0 = never catch up), not a boolean.")])).await?).await);
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            if !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
            {
                return Ok(Val::None);
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &world.call(&value, "strip", Args::default()).await?,
                                    "lstrip",
                                    Args::new([text("+-")]),
                                )
                                .await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1
                                .push_str("grace_minutes must be a whole number of minutes, not ");
                            shown_1 += &shown(world, &value, 'r', "").await?;
                            shown_1.push_str(".");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut minutes = Val::None;
        let mut done_2 = block(async {
            minutes = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str(
                                    "grace_minutes must be a whole number of minutes, not ",
                                );
                                shown_4 += &shown(world, &value, 'r', "").await?;
                                shown_4.push_str(".");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&value, &world.name("builtins:float")?)
            .await?
            && (!equal(world, &value, &minutes).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("grace_minutes must be a whole number of minutes, not ");
                        shown_5 += &shown(world, &value, 'r', "").await?;
                        shown_5.push_str(".");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !('compare: {
            let side_9 = world.look_up("cron.jobs_time:MIN_GRACE_MINUTES").await?;
            let side_7 = minutes.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = world.look_up("cron.jobs_time:MAX_GRACE_MINUTES").await?;
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("grace_minutes must be between ");
                        shown_6 += &shown(
                            world,
                            &world.look_up("cron.jobs_time:MIN_GRACE_MINUTES").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" and ");
                        shown_6 += &shown(
                            world,
                            &world.look_up("cron.jobs_time:MAX_GRACE_MINUTES").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" (0 = never catch up), got ");
                        shown_6 += &shown(world, &minutes, ' ', "").await?;
                        shown_6.push_str(".");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(minutes.clone())
    })
}

/// `cron.jobs_time:normalize_jitter_seconds`
fn normalize_jitter_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "jitter_seconds must be a whole number of seconds, not a boolean.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            if !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
            {
                return Ok(Val::None);
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.call(&value, "strip", Args::default()).await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1
                                .push_str("jitter_seconds must be a whole number of seconds, not ");
                            shown_1 += &shown(world, &value, 'r', "").await?;
                            shown_1.push_str(".");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut seconds = Val::None;
        let mut done_2 = block(async {
            seconds = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str(
                                    "jitter_seconds must be a whole number of seconds, not ",
                                );
                                shown_4 += &shown(world, &value, 'r', "").await?;
                                shown_4.push_str(".");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&value, &world.name("builtins:float")?)
            .await?
            && (!equal(world, &value, &seconds).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("jitter_seconds must be a whole number of seconds, not ");
                        shown_5 += &shown(world, &value, 'r', "").await?;
                        shown_5.push_str(".");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !('compare: {
            let side_9 = Val::Int(0);
            let side_7 = seconds.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = world.look_up("cron.jobs_time:MAX_JITTER_SECONDS").await?;
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("jitter_seconds must be between 0 and ");
                        shown_6 += &shown(
                            world,
                            &world.look_up("cron.jobs_time:MAX_JITTER_SECONDS").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" (0 = no jitter), got ");
                        shown_6 += &shown(world, &seconds, ' ', "").await?;
                        shown_6.push_str(".");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let first_10 = seconds.clone();
            if world.is_true(&first_10).await? {
                first_10
            } else {
                Val::None
            }
        })
    })
}

/// `cron.jobs_time:grace_seconds_override`
fn grace_seconds_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let grace_minutes = locals.take("grace_minutes");
        let mut minutes = Val::None;
        let mut done_1 = block(async {
            minutes = call(
                world,
                "cron.jobs_time:normalize_grace_minutes",
                Args::new([grace_minutes.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "cron.jobs_time:_warn_once",
                        Args::new([
                            world.look_up("cron.jobs_time:GRACE_KEY").await?,
                            grace_minutes.clone(),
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
        Ok(if minutes.is_none() {
            Val::None
        } else {
            op(world, Op::Mul, &minutes, &Val::Int(60)).await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs_time:normalize_timezone", normalize_timezone),
    code!(
        "cron.jobs_time:normalize_grace_minutes",
        normalize_grace_minutes
    ),
    code!(
        "cron.jobs_time:normalize_jitter_seconds",
        normalize_jitter_seconds
    ),
    code!(
        "cron.jobs_time:grace_seconds_override",
        grace_seconds_override
    ),
];
