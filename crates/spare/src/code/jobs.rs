//! `cron.jobs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs:self_removal_delivery_scope`
fn self_removal_delivery_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let marker = call(
            world,
            "cron.jobs:_SelfRemovalDelivery",
            Args::new([job_id.clone()]),
        )
        .await?;
        let token = world
            .call(
                &world.look_up("cron.jobs:_self_removal_delivery").await?,
                "set",
                Args::new([marker.clone()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(marker.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world.look_up("cron.jobs:_self_removal_delivery").await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:self_removal_delivery_allowed`
fn self_removal_delivery_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let marker = world
            .call(
                &world.look_up("cron.jobs:_self_removal_delivery").await?,
                "get",
                Args::default(),
            )
            .await?;
        if marker.is_none()
            || (!equal(world, &world.get(&marker, "job_id").await?, &job_id).await?)
            || !(world.is_true(&world.get(&marker, "removed").await?).await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &call(world, "cron.jobs:load_jobs", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let item_ = thing_4;
                if !(!equal(
                    world,
                    &world.call(&item_, "get", Args::new([text("id")])).await?,
                    &job_id,
                )
                .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.jobs:fire_claim_fence`
fn fire_claim_fence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let expected_owner = locals.take("expected_owner");
        let scope_1 = call(
            world,
            "cron.jobs:_fire_job_lock",
            Args::new([job_id.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let acquired = entered_3;
            if !world.is_true(&acquired).await? {
                locals.give(Val::Bool(false)).await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut owns_claim = Val::None;
            let scope_4 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let job = {
                    let mut found_6 = None;
                    let mut each_8 = Each::of(
                        world,
                        &call(world, "cron.jobs:load_jobs", Args::default()).await?,
                    )
                    .await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let item_ = thing_9;
                        if !(equal(
                            world,
                            &world.call(&item_, "get", Args::new([text("id")])).await?,
                            &job_id,
                        )
                        .await?)
                        {
                            continue;
                        }
                        found_6 = Some(item_.clone());
                        break 'search_7;
                    }
                    match found_6 {
                        Some(found_6) => found_6,
                        None => Val::None,
                    }
                };
                let claim = if world
                    .is_instance(&job, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(&job, "get", Args::new([text("fire_claim")]))
                        .await?
                } else {
                    Val::None
                };
                owns_claim = {
                    let first_10 = Val::Bool(
                        world
                            .is_instance(&claim, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_10).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world.call(&claim, "get", Args::new([text("by")])).await?,
                                &expected_owner,
                            )
                            .await?,
                        )
                    } else {
                        first_10
                    }
                };
                if job.is_none() {
                    owns_claim = call(
                        world,
                        "cron.jobs:self_removal_delivery_allowed",
                        Args::new([job_id.clone()]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            locals.give(owns_claim.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:job_payload_is_empty`
fn job_payload_is_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "cron.jobs:_coerce_job_text",
                            Args::new([world
                                .call(&job, "get", Args::new([text("prompt")]))
                                .await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "cron.jobs:_coerce_job_text",
                                Args::new([world
                                    .call(&job, "get", Args::new([text("script")]))
                                    .await?]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_normalize_skill_list",
                    Args::new([
                        world.call(&job, "get", Args::new([text("skill")])).await?,
                        world.call(&job, "get", Args::new([text("skills")])).await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    text("prompt"),
                    text("script"),
                    text("skill"),
                    text("skills"),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if (contains(world, &job, &k).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.jobs:is_job_runnable`
fn is_job_runnable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "cron.jobs:_has_pause_marker",
                                Args::new([job.clone()]),
                            )
                            .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `cron.jobs:effective_job_state`
fn effective_job_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let stored = world
            .call(
                &call(
                    world,
                    "cron.jobs:_coerce_job_text",
                    Args::new([world.call(&job, "get", Args::new([text("state")])).await?]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &set(world, vec![text("completed"), text("error")]).await?,
            &stored,
        )
        .await?
        {
            return Ok(stored.clone());
        }
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                    .await?,
            )
            .await?)
        {
            if world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_has_pause_marker",
                        Args::new([job.clone()]),
                    )
                    .await?,
                )
                .await?
                || (equal(world, &stored, &text("paused")).await?)
            {
                return Ok(text("paused"));
            }
            return Ok({
                let first_1 = stored.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("paused")
                }
            });
        }
        if (equal(world, &stored, &text("paused")).await?)
            || world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("paused_at")]))
                        .await?,
                )
                .await?
        {
            return Ok(text("scheduled"));
        }
        Ok({
            let first_2 = stored.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("scheduled")
            }
        })
    })
}

/// `cron.jobs:is_terminal_job`
fn is_terminal_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(Val::Bool(
            contains(
                world,
                &set(world, vec![text("completed"), text("error")]).await?,
                &world.call(&job, "get", Args::new([text("state")])).await?,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:ensure_dirs`
fn ensure_dirs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = call(world, "cron.jobs:_current_cron_store", Args::default()).await?;
        call(
            world,
            "cron.jobs:_ensure_cron_dir",
            Args::new([world.get(&store, "cron_dir").await?]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_ensure_cron_dir",
            Args::new([world.get(&store, "output_dir").await?]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_secure_dir",
            Args::new([world.get(&store, "cron_dir").await?]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_secure_dir",
            Args::new([world.get(&store, "output_dir").await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:normalize_repeat_value`
fn normalize_repeat_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut repeat = locals.take("repeat");
        if repeat.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&repeat, &world.name("builtins:str")?)
            .await?
        {
            let repeat_str = world
                .call(
                    &world.call(&repeat, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if contains(
                world,
                &Val::tuple([
                    text("forever"),
                    text("infinite"),
                    text("inf"),
                    text("none"),
                    text(""),
                ]),
                &repeat_str,
            )
            .await?
            {
                return Ok(Val::None);
            }
            if contains(
                world,
                &Val::tuple([text("once"), text("one"), text("1x")]),
                &repeat_str,
            )
            .await?
            {
                return Ok(Val::Int(1));
            }
            let mut done_1 = block(async {
                repeat = call(world, "builtins:int", Args::new([repeat_str.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("Invalid repeat value ");
                                    shown_3 += &shown(world, &repeat, 'r', "").await?;
                                    shown_3.push_str(": use an integer, 'forever', or 'once'.");
                                    Val::from(shown_3)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(
            if ordered(world, &repeat, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                Val::None
            } else {
                call(world, "builtins:int", Args::new([repeat.clone()])).await?
            },
        )
    })
}

/// `cron.jobs:parse_duration`
fn parse_duration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut s = locals.take("s");
        s = world
            .call(
                &world.call(&s, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let match_ = call(
            world,
            "re:match",
            Args::new([
                text("^(\\d*)\\s*(m|min|mins|minute|minutes|h|hr|hrs|hour|hours|d|day|days)$"),
                s.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&match_).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Invalid duration: '");
shown_1 += &shown(world, &s, ' ', "").await?;
shown_1.push_str("'. Use format like '30m', '2h', '1d', or a bare unit like 'hour' (defaults to 1).");
Val::from(shown_1) }])).await?).await);
        }
        let value = if world
            .is_true(
                &world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?]),
            )
            .await?
        } else {
            Val::Int(1)
        };
        op(
            world,
            Op::Mul,
            &value,
            &item(
                world,
                &world.look_up("cron.jobs:_DURATION_MULTIPLIERS").await?,
                &item(
                    world,
                    &world
                        .call(&match_, "group", Args::new([Val::Int(2)]))
                        .await?,
                    &Val::Int(0),
                )
                .await?,
            )
            .await?,
        )
        .await
    })
}

/// `cron.jobs:parse_schedule`
fn parse_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut schedule = locals.take("schedule");
        let timezone = locals.take("timezone");
        schedule = world.call(&schedule, "strip", Args::default()).await?;
        let original = schedule.clone();
        let schedule_lower = world.call(&schedule, "lower", Args::default()).await?;
        let is_every = world
            .call(&schedule_lower, "startswith", Args::new([text("every ")]))
            .await?;
        let rest = if world.is_true(&is_every).await? {
            world
                .call(
                    &item(
                        world,
                        &schedule,
                        &slice(world, Val::Int(6), Val::None, Val::None).await?,
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            schedule_lower.clone()
        };
        let cron_expr = call(
            world,
            "cron.jobs:_natural_every_to_cron",
            Args::new([rest.clone()]),
        )
        .await?;
        if !cron_expr.is_none() {
            let example = if world.is_true(&is_every).await? {
                text("every monday 9am")
            } else {
                text("weekdays at 9am")
            };
            return call(
                world,
                "cron.jobs:_cron_schedule",
                Args::new([
                    cron_expr.clone(),
                    original.clone(),
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("Weekday/time schedules like '");
                        shown_1 += &shown(world, &example, ' ', "").await?;
                        shown_1.push_str("' require the 'croniter' package.");
                        Val::from(shown_1)
                    },
                    text("schedule"),
                ]),
            )
            .await;
        }
        if world.is_true(&is_every).await? {
            return call(
                world,
                "cron.jobs:_interval_schedule",
                Args::new([
                    call(world, "cron.jobs:parse_duration", Args::new([rest.clone()])).await?,
                ]),
            )
            .await;
        }
        let parts = world.call(&schedule, "split", Args::default()).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(5),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && {
                let mut found_2 = true;
                let mut each_4 = Each::of(
                    world,
                    &item(
                        world,
                        &parts,
                        &slice(world, Val::None, Val::Int(5), Val::None).await?,
                    )
                    .await?,
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let p = thing_5;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "re:match",
                                Args::new([text("^[A-Za-z\\d\\*\\-,/]+$"), p.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_2 = false;
                        break 'search_3;
                    }
                }
                found_2
            }
        {
            return call(
                world,
                "cron.jobs:_cron_schedule",
                Args::new([
                    schedule.clone(),
                    schedule.clone(),
                    text("Cron expressions require 'croniter' package."),
                    text("cron expression"),
                ]),
            )
            .await;
        }
        if (contains(world, &schedule, &text("T")).await?)
            || world
                .is_true(
                    &call(
                        world,
                        "re:match",
                        Args::new([text("^\\d{4}-\\d{2}-\\d{2}"), schedule.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let mut done_6 = block(async {
                let mut dt = world
                    .call(
                        &world.look_up("cron.jobs:datetime").await?,
                        "fromisoformat",
                        Args::new([schedule.clone()]),
                    )
                    .await?;
                if world.get(&dt, "tzinfo").await?.is_none() {
                    dt = world
                        .call(
                            &dt,
                            "replace",
                            Args::default().with("tzinfo", {
                                let first_7 = world
                                    .call(
                                        &world.look_up("cron.jobs:jobs_time").await?,
                                        "zone_for_job",
                                        Args::new([timezone.clone()]),
                                    )
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    world
                                        .get(
                                            &call(world, "cron.jobs:_hermes_now", Args::default())
                                                .await?,
                                            "tzinfo",
                                        )
                                        .await?
                                }
                            }),
                        )
                        .await?;
                }
                return Ok(Flow::Return({
                    let new_8 = NewDict::default();
                    new_8.put(text("kind"), text("once"));
                    new_8.put(
                        text("run_at"),
                        world.call(&dt, "isoformat", Args::default()).await?,
                    );
                    new_8.put(text("display"), {
                        let mut shown_9 = String::new();
                        shown_9.push_str("once at ");
                        shown_9 += &shown(
                            world,
                            &world
                                .call(&dt, "strftime", Args::new([text("%Y-%m-%d %H:%M")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_9)
                    });
                    new_8.done()
                }));
            })
            .await;
            if let Err(error_10) = &done_6 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                    let e = Val::from(error_10.clone());
                    done_6 = block(async {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_11 = String::new();
                                    shown_11.push_str("Invalid timestamp '");
                                    shown_11 += &shown(world, &schedule, ' ', "").await?;
                                    shown_11.push_str("': ");
                                    shown_11 += &shown(world, &e, ' ', "").await?;
                                    Val::from(shown_11)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(
                &world
                    .call(&schedule_lower, "startswith", Args::new([text("in ")]))
                    .await?,
            )
            .await?
        {
            let duration_str = world
                .call(
                    &item(
                        world,
                        &schedule,
                        &slice(world, Val::Int(3), Val::None, Val::None).await?,
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let mut minutes = Val::None;
            let mut done_12 = block(async {
                minutes = call(
                    world,
                    "cron.jobs:parse_duration",
                    Args::new([duration_str.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                    done_12 = block(async {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("Invalid duration '");
                                    shown_14 += &shown(world, &duration_str, ' ', "").await?;
                                    shown_14.push_str("' after 'in '. Use e.g. 'in 30m', 'in 2h'.");
                                    Val::from(shown_14)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let now = call(world, "cron.jobs:_hermes_now", Args::default()).await?;
            let run_at = world
                .call(
                    &op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &now,
                                "astimezone",
                                Args::new([world.look_up("cron.jobs:UTC").await?]),
                            )
                            .await?,
                        &call(
                            world,
                            "cron.jobs:timedelta",
                            Args::default().with("minutes", minutes.clone()),
                        )
                        .await?,
                    )
                    .await?,
                    "astimezone",
                    Args::new([world.get(&now, "tzinfo").await?]),
                )
                .await?;
            return Ok({
                let new_15 = NewDict::default();
                new_15.put(text("kind"), text("once"));
                new_15.put(
                    text("run_at"),
                    world.call(&run_at, "isoformat", Args::default()).await?,
                );
                new_15.put(text("display"), {
                    let mut shown_16 = String::new();
                    shown_16.push_str("once in ");
                    shown_16 += &shown(world, &duration_str, ' ', "").await?;
                    Val::from(shown_16)
                });
                new_15.done()
            });
        }
        let scope_17 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:ValueError")?]),
        )
        .await?;
        enter(world, &scope_17).await?;
        let done_18 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "cron.jobs:_interval_schedule",
                    Args::new([call(
                        world,
                        "cron.jobs:parse_duration",
                        Args::new([schedule.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_17, done_18).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_19 = String::new();
shown_19.push_str("Invalid schedule '");
shown_19 += &shown(world, &original, ' ', "").await?;
shown_19.push_str("'. Use:\n  - Interval: '30m', 'every 30m', 'every 2h' (recurring)\n  - One-shot delay: 'in 30m', 'in 2h' (fires once)\n  - Weekly/daily: 'every monday 9am', 'weekdays at 9am' (recurring)\n  - Cron: '0 9 * * *' (cron expression)\n  - Timestamp: '2026-02-03T14:00:00' (one-shot at time)");
Val::from(shown_19) }])).await?).await);
    })
}

/// `cron.jobs:compute_next_run`
fn compute_next_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let last_run_at = locals.take("last_run_at");
        let timezone = locals.take("timezone");
        let now = call(world, "cron.jobs:_hermes_now", Args::default()).await?;
        if !(world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let kind = world
            .call(&schedule, "get", Args::new([text("kind")]))
            .await?;
        let job_zone = world
            .call(
                &world.look_up("cron.jobs:jobs_time").await?,
                "zone_for_job",
                Args::new([timezone.clone()]),
            )
            .await?;
        if equal(world, &kind, &text("once")).await? {
            return call(
                world,
                "cron.jobs:_recoverable_oneshot_run_at",
                Args::new([schedule.clone(), now.clone()])
                    .with("last_run_at", last_run_at.clone())
                    .with("zone", job_zone.clone()),
            )
            .await;
        }
        let base_time = {
            let first_1 = if world.is_true(&last_run_at).await? {
                call(
                    world,
                    "cron.jobs:_parse_aware",
                    Args::new([last_run_at.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                now.clone()
            }
        };
        if equal(world, &kind, &text("interval")).await? {
            let minutes = world
                .call(&schedule, "get", Args::new([text("minutes")]))
                .await?;
            if minutes.is_none() {
                return Ok(Val::None);
            }
            let next_run = op(
                world,
                Op::Add,
                &world
                    .call(
                        &base_time,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                &call(
                    world,
                    "cron.jobs:timedelta",
                    Args::default().with("minutes", minutes.clone()),
                )
                .await?,
            )
            .await?;
            return world
                .call(
                    &world
                        .call(
                            &next_run,
                            "astimezone",
                            Args::new([world.get(&base_time, "tzinfo").await?]),
                        )
                        .await?,
                    "isoformat",
                    Args::default(),
                )
                .await;
        }
        if equal(world, &kind, &text("cron")).await? {
            let expr = world
                .call(&schedule, "get", Args::new([text("expr")]))
                .await?;
            if !world.is_true(&expr).await? {
                return Ok(Val::None);
            }
            if !(world
                .is_true(&call(world, "cron.jobs:_ensure_croniter", Args::default()).await?)
                .await?)
            {
                world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Cannot compute next run for cron schedule %r: 'croniter' is not installed. croniter is a core dependency as of v0.9.x; reinstall hermes-agent or run 'pip install croniter' in your runtime env (interpreter: %s)."), expr.clone(), world.look_up("sys:executable").await?])).await?;
                return Ok(Val::None);
            }
            let zone = {
                let first_3 = job_zone.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let first_2 =
                            call(world, "cron.jobs:get_timezone", Args::default()).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world.get(&base_time, "tzinfo").await?
                        }
                    }
                }
            };
            if world.look_up("cron.jobs:croniter").await?.is_none() {
                return Ok(Val::None);
            }
            let base_wall = world
                .call(
                    &world
                        .call(&base_time, "astimezone", Args::new([zone.clone()]))
                        .await?,
                    "replace",
                    Args::default().with("tzinfo", Val::None),
                )
                .await?;
            let it = call(
                world,
                "cron.jobs:croniter",
                Args::new([expr.clone(), base_wall.clone()]),
            )
            .await?;
            let base_ts = world.call(&base_time, "timestamp", Args::default()).await?;
            let mut next_wall = world
                .call(
                    &it,
                    "get_next",
                    Args::new([world.look_up("cron.jobs:datetime").await?]),
                )
                .await?;
            let mut fold = Val::None;
            let mut candidate = Val::None;
            let mut each_4 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let _unused = thing_5;
                let mut each_6 = Each::of(world, &Val::tuple([Val::Int(0), Val::Int(1)])).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    fold = thing_7;
                    candidate = world
                        .call(
                            &next_wall,
                            "replace",
                            Args::default()
                                .with("tzinfo", zone.clone())
                                .with("fold", fold.clone()),
                        )
                        .await?;
                    if ordered(
                        world,
                        &world.call(&candidate, "timestamp", Args::default()).await?,
                        &base_ts,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        return world.call(&candidate, "isoformat", Args::default()).await;
                    }
                }
                next_wall = world
                    .call(
                        &it,
                        "get_next",
                        Args::new([world.look_up("cron.jobs:datetime").await?]),
                    )
                    .await?;
            }
            return world
                .call(
                    &world
                        .call(
                            &next_wall,
                            "replace",
                            Args::default().with("tzinfo", zone.clone()),
                        )
                        .await?,
                    "isoformat",
                    Args::default(),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:ticker_heartbeat_writer_alive`
fn ticker_heartbeat_writer_alive(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = call(
            world,
            "cron.jobs:_read_marker_fields",
            Args::new([text("ticker_heartbeat")]),
        )
        .await?;
        let mut done_1 = block(async {
            let pid_exists_stdlib = world
                .look_up("hermes_cli._subprocess_compat:pid_exists_stdlib")
                .await?;
            return Ok(Flow::Return({
                let first_2 = Val::Bool(
                    ordered(
                        world,
                        &call(world, "builtins:len", Args::new([fields.clone()])).await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                );
                if world.is_true(&first_2).await? {
                    world
                        .call(
                            &pid_exists_stdlib,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &fields, &Val::Int(1)).await?]),
                            )
                            .await?]),
                        )
                        .await?
                } else {
                    first_2
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `cron.jobs:get_ticker_heartbeat_age`
fn get_ticker_heartbeat_age(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "cron.jobs:_epoch_file_age",
            Args::new([text("ticker_heartbeat")]),
        )
        .await
    })
}

/// `cron.jobs:get_ticker_success_age`
fn get_ticker_success_age(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "cron.jobs:_epoch_file_age",
            Args::new([text("ticker_last_success")]),
        )
        .await
    })
}

/// `cron.jobs:record_ticker_error`
fn record_ticker_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "cron.jobs:_write_marker",
            Args::new([
                text("ticker_last_error"),
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &call(world, "time:time", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("\n");
                    shown_1 += &shown(
                        world,
                        &world.call(&message, "strip", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("\n");
                    Val::from(shown_1)
                },
                text(".terr_"),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:load_jobs`
fn load_jobs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs_file = world
            .get(
                &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                "jobs_file",
            )
            .await?;
        call(world, "cron.jobs:ensure_dirs", Args::default()).await?;
        let pre_read_stamp = call(
            world,
            "cron.jobs:_jobs_file_stamp",
            Args::new([jobs_file.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&jobs_file, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "cron.jobs:_record_load_stamp",
                Args::new([Val::None]),
            )
            .await?;
            return Ok(list(vec![]));
        }
        let mut data = Val::None;
        let mut strict_retry = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "cron.jobs:_parse_jobs_file",
                    Args::new([jobs_file.clone()]),
                )
                .await?,
            )
            .await?;
            data = part_2;
            strict_retry = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.jobs:logger").await?,
                            "error",
                            Args::new([text("IOError reading jobs.json: %s"), e.clone()]),
                        )
                        .await?;
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("Failed to read cron database: ");
                                shown_5 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                        &e,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.jobs:logger").await?,
                            "error",
                            Args::new([text("Failed to auto-repair jobs.json: %s"), e.clone()]),
                        )
                        .await?;
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("Cron database corrupted and unrepairable: ");
                                shown_6 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                        &e,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut repair = if world.is_true(&strict_retry).await? {
            text("had invalid control characters")
        } else {
            Val::None
        };
        let notes = list(vec![]);
        let mut unmergeable = Val::Bool(false);
        let mut jobs = Val::None;
        if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            jobs = world
                .call(&data, "get", Args::new([text("jobs"), list(vec![])]))
                .await?;
            if world
                .is_instance(&jobs, &world.name("builtins:dict")?)
                .await?
            {
                let skipped = list({
                    let mut all_7 = Vec::new();
                    let mut each_8 =
                        Each::of(world, &world.call(&jobs, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let k = part_10;
                        let v = part_11;
                        if !(!(world.is_instance(&v, &world.name("builtins:dict")?).await?)) {
                            continue;
                        }
                        all_7.push(k.clone());
                    }
                    all_7
                });
                if world.is_true(&skipped).await? {
                    world
                        .call(
                            &notes,
                            "append",
                            Args::new([{
                                let mut shown_12 = String::new();
                                shown_12.push_str("Skipping ");
                                shown_12 += &shown(
                                    world,
                                    &call(world, "builtins:len", Args::new([skipped.clone()]))
                                        .await?,
                                    ' ',
                                    "d",
                                )
                                .await?;
                                shown_12.push_str(" non-dict entr");
                                shown_12 += &shown(
                                    world,
                                    &if equal(
                                        world,
                                        &call(world, "builtins:len", Args::new([skipped.clone()]))
                                            .await?,
                                        &Val::Int(1),
                                    )
                                    .await?
                                    {
                                        text("y")
                                    } else {
                                        text("ies")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_12.push_str(" in id-keyed jobs map: ");
                                shown_12 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([call(
                                                world,
                                                "builtins:map",
                                                Args::new([
                                                    world.name("builtins:repr")?,
                                                    skipped.clone(),
                                                ]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            }]),
                        )
                        .await?;
                }
                jobs = list({
                    let mut all_13 = Vec::new();
                    let mut each_14 =
                        Each::of(world, &world.call(&jobs, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let [part_16, part_17] = unpack(world, &thing_15).await?;
                        let k = part_16;
                        let v = part_17;
                        if !(world.is_instance(&v, &world.name("builtins:dict")?).await?) {
                            continue;
                        }
                        all_13.push({
                            let new_18 = NewDict::default();
                            new_18.all(&v, world).await?;
                            new_18.put(text("id"), {
                                let first_19 =
                                    world.call(&v, "get", Args::new([text("id")])).await?;
                                if world.is_true(&first_19).await? {
                                    first_19
                                } else {
                                    k.clone()
                                }
                            });
                            new_18.done()
                        });
                    }
                    all_13
                });
                repair = text("id-keyed jobs map flattened to list");
                unmergeable = Val::Bool(true);
            } else if !(world
                .is_instance(&jobs, &world.name("builtins:list")?)
                .await?)
            {
                world
                    .call(
                        &notes,
                        "append",
                        Args::new([{
                            let mut shown_20 = String::new();
                            shown_20.push_str("Replacing invalid jobs.json 'jobs' field (");
                            shown_20 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([jobs.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_20.push_str(") with an empty list");
                            Val::from(shown_20)
                        }]),
                    )
                    .await?;
                jobs = list(vec![]);
                repair = text("invalid jobs field replaced with list");
                unmergeable = Val::Bool(true);
            }
        } else if world
            .is_instance(&data, &world.name("builtins:list")?)
            .await?
        {
            jobs = data.clone();
            repair = text("bare list wrapped as dict");
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_21 = String::new();
                        shown_21
                            .push_str("Cron database corrupted: expected {'jobs': [...]}, got ");
                        shown_21 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([data.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_21)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let junk = list({
            let mut all_22 = Vec::new();
            let mut each_23 = Each::of(world, &jobs).await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let j = thing_24;
                if !(!(world.is_instance(&j, &world.name("builtins:dict")?).await?)) {
                    continue;
                }
                all_22.push(j.clone());
            }
            all_22
        });
        if world.is_true(&junk).await? {
            world
                .call(
                    &notes,
                    "append",
                    Args::new([{
                        let mut shown_25 = String::new();
                        shown_25.push_str("Skipping ");
                        shown_25 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([junk.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_25.push_str(" non-object entr");
                        shown_25 += &shown(
                            world,
                            &if equal(
                                world,
                                &call(world, "builtins:len", Args::new([junk.clone()])).await?,
                                &Val::Int(1),
                            )
                            .await?
                            {
                                text("y")
                            } else {
                                text("ies")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_25.push_str(" in jobs.json (types: ");
                        shown_25 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([set(world, {
                                            let mut all_26 = Vec::new();
                                            let mut each_27 = Each::of(world, &junk).await?;
                                            while let Some(thing_28) = each_27.next(world).await? {
                                                let j = thing_28;
                                                all_26.push(
                                                    world
                                                        .get(
                                                            &call(
                                                                world,
                                                                "builtins:type",
                                                                Args::new([j.clone()]),
                                                            )
                                                            .await?,
                                                            "__name__",
                                                        )
                                                        .await?,
                                                );
                                            }
                                            all_26
                                        })
                                        .await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_25.push_str(")");
                        Val::from(shown_25)
                    }]),
                )
                .await?;
            jobs = list({
                let mut all_29 = Vec::new();
                let mut each_30 = Each::of(world, &jobs).await?;
                while let Some(thing_31) = each_30.next(world).await? {
                    let j = thing_31;
                    if !(world.is_instance(&j, &world.name("builtins:dict")?).await?) {
                        continue;
                    }
                    all_29.push(j.clone());
                }
                all_29
            });
            repair = {
                let first_32 = repair.clone();
                if world.is_true(&first_32).await? {
                    first_32
                } else {
                    text("non-object entries dropped")
                }
            };
        }
        let mut each_33 = Each::of(world, &jobs).await?;
        while let Some(thing_34) = each_33.next(world).await? {
            let job = thing_34;
            let rep = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world
                .is_instance(&rep, &world.name("builtins:dict")?)
                .await?
                && (contains(world, &rep, &text("completed")).await?)
                && ((!is_same(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([item(world, &rep, &text("completed")).await?]),
                    )
                    .await?,
                    &world.name("builtins:int")?,
                )) || (ordered(
                    world,
                    &item(world, &rep, &text("completed")).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_lt,
                )
                .await?))
            {
                let mut done_35 = block(async {
                    put_item(
                        world,
                        &rep,
                        &text("completed"),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &rep, &text("completed")).await?]),
                                )
                                .await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_36) = &done_35 {
                    let error_36 = error_36.clone();
                    if takes(
                        world,
                        &error_36,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                            world.name("builtins:OverflowError")?,
                        ]),
                    )
                    .await?
                    {
                        done_35 = block(async {
                            put_item(world, &rep, &text("completed"), Val::Int(0)).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_35? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                repair = {
                    let first_37 = repair.clone();
                    if world.is_true(&first_37).await? {
                        first_37
                    } else {
                        text("invalid repeat.completed normalized")
                    }
                };
            }
        }
        if world.is_true(&repair).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.look_up("cron.jobs:_jobs_lock_state").await?,
                            text("depth"),
                            Val::Int(0),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                let scope_38 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
                enter(world, &scope_38).await?;
                let done_39 = block(async {
                    return Ok(Flow::Return(
                        call(world, "cron.jobs:load_jobs", Args::default()).await?,
                    ));
                })
                .await;
                match leave(world, &scope_38, done_39).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            let mut each_40 = Each::of(world, &notes).await?;
            while let Some(thing_41) = each_40.next(world).await? {
                let note = thing_41;
                world
                    .call(
                        &world.look_up("cron.jobs:logger").await?,
                        "warning",
                        Args::new([text("%s"), note.clone()]),
                    )
                    .await?;
            }
            let mut done_42 = block(async {
                call(
                    world,
                    "cron.jobs:save_jobs",
                    Args::new([jobs.clone()]).with("replace", {
                        let first_43 = unmergeable.clone();
                        if world.is_true(&first_43).await? {
                            Val::Bool(
                                call(world, "cron.jobs:_peek_jobs_unlocked", Args::default())
                                    .await?
                                    .is_none(),
                            )
                        } else {
                            first_43
                        }
                    }),
                )
                .await?;
                world
                    .call(
                        &world.look_up("cron.jobs:logger").await?,
                        "warning",
                        Args::new([text("Auto-repaired jobs.json (%s)"), repair.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_44) = &done_42 {
                let error_44 = error_44.clone();
                if takes(world, &error_44, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_44.clone());
                    done_42 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:store_health").await?,
                                "note_unwritable",
                                Args::new([
                                    exc.clone(),
                                    {
                                        let mut shown_45 = String::new();
                                        shown_45.push_str("jobs.json repair (");
                                        shown_45 += &shown(world, &repair, ' ', "").await?;
                                        shown_45.push_str(") not persisted");
                                        Val::from(shown_45)
                                    },
                                    text("load"),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_42? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        call(
            world,
            "cron.jobs:_record_load_stamp",
            Args::new([pre_read_stamp.clone()]),
        )
        .await?;
        Ok(jobs.clone())
    })
}

/// `cron.jobs:save_jobs`
fn save_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let removed_ids = locals.take("removed_ids");
        let replace = locals.take("replace");
        let scope_1 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&removed_ids).await? {
                let retire_paused_drafts = world
                    .look_up("cron.job_definition:retire_paused_drafts")
                    .await?;
                world
                    .call(
                        &retire_paused_drafts,
                        "__call__",
                        Args::new([
                            call(world, "cron.jobs:_peek_jobs_unlocked", Args::default()).await?,
                            removed_ids.clone(),
                        ]),
                    )
                    .await?;
            }
            call(
                world,
                "cron.jobs:_save_jobs_unlocked",
                Args::new([jobs.clone()])
                    .with("removed_ids", removed_ids.clone())
                    .with("replace", replace.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:get_job`
fn get_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let job = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "cron.jobs:load_jobs", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let j = thing_4;
                if !(equal(world, &item(world, &j, &text("id")).await?, &job_id).await?) {
                    continue;
                }
                found_1 = Some(j.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        Ok(if !job.is_none() {
            call(
                world,
                "cron.jobs:_normalize_job_record",
                Args::new([job.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `cron.jobs:update_job`
fn update_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.shared("job_id");
        let updates = locals.shared("updates");
        let bad_fields = world
            .call(
                &world.look_up("cron.jobs:_IMMUTABLE_JOB_FIELDS").await?,
                "intersection",
                Args::new([{
                    let first_1 = updates.get();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?;
        if world.is_true(&bad_fields).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Cron job field(s) cannot be updated: ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([bad_fields.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let apply = world.closure(
            "cron.jobs:update_job.<locals>.apply",
            &[],
            update_job_apply,
            vec![
                Param {
                    name: "jobs",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "i",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
            ],
            &[("job_id", &job_id), ("updates", &updates)],
        );
        call(
            world,
            "cron.jobs:_with_job",
            Args::new([job_id.get(), apply.clone()]),
        )
        .await
    })
}

/// `cron.jobs:update_job.<locals>.apply`
fn update_job_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let i = locals.take("i");
        let job = locals.take("job");
        let job_id = locals.shared("job_id");
        let updates = locals.shared("updates");
        call(
            world,
            "cron.jobs:_rederive_repeat_for_schedule_change",
            Args::new([job.clone(), updates.get()]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_normalize_job_updates",
            Args::new([job.clone(), updates.get()]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_apply_pin_update",
            Args::new([job.clone(), updates.get()]),
        )
        .await?;
        let updated = call(
            world,
            "cron.jobs:_apply_skill_fields",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.all(&job, world).await?;
                new_1.all(&updates.get(), world).await?;
                new_1.done()
            }]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_reject_terminal_activation",
            Args::new([job.clone(), updated.clone(), job_id.get()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &set(
                            world,
                            vec![
                                text("monitor_script"),
                                text("monitor_url"),
                                text("no_agent"),
                                text("script"),
                            ],
                        )
                        .await?,
                        "intersection",
                        Args::new([updates.get()]),
                    )
                    .await?,
            )
            .await?
        {
            call(
                world,
                "cron.jobs:_validate_job_mode_invariants",
                Args::new([
                    {
                        let first_2 = world
                            .call(&updated, "get", Args::new([text("monitor_script")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    },
                    {
                        let first_3 = world
                            .call(&updated, "get", Args::new([text("monitor_url")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::None
                        }
                    },
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&updated, "get", Args::new([text("no_agent")]))
                            .await?]),
                    )
                    .await?,
                    call(
                        world,
                        "cron.jobs:_normalize_job_optional_text",
                        Args::new([world
                            .call(&updated, "get", Args::new([text("script")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        if {
            let mut found_4 = false;
            let mut each_6 =
                Each::of(world, &world.look_up("cron.jobs:_PAYLOAD_FIELDS").await?).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let k = thing_7;
                if (contains(world, &updates.get(), &k).await?) {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } && world
            .is_true(
                &call(
                    world,
                    "cron.jobs:job_payload_is_empty",
                    Args::new([updated.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([world.look_up("cron.jobs:EMPTY_PAYLOAD_ERROR").await?]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(
                        &set(world, vec![text("timezone"), text("grace_minutes")]).await?,
                        "intersection",
                        Args::new([updates.get()]),
                    )
                    .await?,
            )
            .await?
        {
            call(
                world,
                "cron.jobs:validate_schedule_knobs",
                Args::new([
                    {
                        let first_8 = world
                            .call(&updated, "get", Args::new([text("schedule")]))
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            NewDict::default().done()
                        }
                    },
                    world
                        .call(&updated, "get", Args::new([text("timezone")]))
                        .await?,
                    world
                        .call(&updated, "get", Args::new([text("grace_minutes")]))
                        .await?,
                ]),
            )
            .await?;
            world
                .call(
                    &world.look_up("cron.jobs:jobs_time").await?,
                    "prune_inherited_knobs",
                    Args::new([updated.clone()]),
                )
                .await?;
        }
        if contains(world, &updates.get(), &text("jitter_seconds")).await? {
            world
                .call(
                    &world.look_up("cron.jobs:jobs_time").await?,
                    "prune_inherited_knobs",
                    Args::new([updated.clone()]),
                )
                .await?;
        }
        if contains(world, &updates.get(), &text("schedule")).await? {
            call(
                world,
                "cron.jobs:_apply_schedule_update",
                Args::new([updated.clone(), updates.get(), job_id.get()]),
            )
            .await?;
            let clear_quota_hold = world.look_up("cron.quota_hold:clear_state").await?;
            world
                .call(&clear_quota_hold, "__call__", Args::new([updated.clone()]))
                .await?;
        } else if (contains(world, &updates.get(), &text("timezone")).await?)
            && (!equal(
                world,
                &world
                    .call(&updated, "get", Args::new([text("state")]))
                    .await?,
                &text("paused"),
            )
            .await?)
        {
            let recomputed = call(
                world,
                "cron.jobs:compute_next_run",
                Args::new([item(world, &updated, &text("schedule")).await?]).with(
                    "timezone",
                    world
                        .call(&updated, "get", Args::new([text("timezone")]))
                        .await?,
                ),
            )
            .await?;
            if !recomputed.is_none() {
                put_item(world, &updated, &text("next_run_at"), recomputed.clone()).await?;
            }
        }
        if world
            .is_true(
                &world
                    .call(
                        &set(
                            world,
                            vec![
                                text("schedule"),
                                text("next_run_at"),
                                text("enabled"),
                                text("state"),
                                text("timezone"),
                            ],
                        )
                        .await?,
                        "intersection",
                        Args::new([updates.get()]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &updated,
                    "pop",
                    Args::new([text("pending_slot"), Val::None]),
                )
                .await?;
        }
        call(
            world,
            "cron.jobs:_fill_missing_next_run",
            Args::new([updated.clone()]),
        )
        .await?;
        call(
            world,
            "cron.jobs:_reject_terminal_activation",
            Args::new([job.clone(), updated.clone(), job_id.get()]),
        )
        .await?;
        put_item(world, &jobs, &i, updated.clone()).await?;
        call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
        call(
            world,
            "cron.jobs:_normalize_job_record",
            Args::new([updated.clone()]),
        )
        .await
    })
}

/// `cron.jobs:pause_job`
fn pause_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let reason = locals.take("reason");
        let skip_missed = locals.take("skip_missed");
        let job = call(
            world,
            "cron.jobs:resolve_job_ref",
            Args::new([job_id.clone()]),
        )
        .await?;
        if !world.is_true(&job).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(&call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()])).await?)
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_is_recoverable_error_job",
                        Args::new([job.clone()]),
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
                        shown_1.push_str("Cannot pause '");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([
                                        text("name"),
                                        item(world, &job, &text("id")).await?,
                                    ]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("': it has finished and has no scheduled runs left.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "cron.jobs:update_job",
            Args::new([item(world, &job, &text("id")).await?, {
                let new_2 = NewDict::default();
                new_2.put(text("enabled"), Val::Bool(false));
                new_2.put(text("state"), text("paused"));
                new_2.put(
                    text("paused_at"),
                    world
                        .call(
                            &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                );
                new_2.put(text("paused_reason"), reason.clone());
                new_2
                    .all(
                        &if world.is_true(&skip_missed).await? {
                            {
                                let new_3 = NewDict::default();
                                new_3.put(
                                    world.look_up("cron.jobs:SKIP_MISSED_ON_RESUME").await?,
                                    Val::Bool(true),
                                );
                                new_3.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_2.done()
            }]),
        )
        .await
    })
}

/// `cron.jobs:resume_job`
fn resume_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let job = call(
            world,
            "cron.jobs:resolve_job_ref",
            Args::new([job_id.clone()]),
        )
        .await?;
        if !world.is_true(&job).await? {
            return Ok(Val::None);
        }
        let stored_next = world
            .call(&job, "get", Args::new([text("next_run_at")]))
            .await?;
        let stored_dt = if world.is_true(&stored_next).await? {
            call(
                world,
                "cron.jobs:_parse_aware",
                Args::new([stored_next.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let skip_missed = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &job,
                    "get",
                    Args::new([world.look_up("cron.jobs:SKIP_MISSED_ON_RESUME").await?]),
                )
                .await?]),
        )
        .await?;
        let mut next_run_at = Val::None;
        if (contains(
            world,
            &set(world, vec![text("cron"), text("interval")]).await?,
            &world
                .call(
                    &item(world, &job, &text("schedule")).await?,
                    "get",
                    Args::new([text("kind")]),
                )
                .await?,
        )
        .await?)
            && !world.is_true(&skip_missed).await?
            && !stored_dt.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_instant_at_or_before",
                        Args::new([
                            stored_dt.clone(),
                            call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            next_run_at = stored_next.clone();
            world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s' resumed with occurrence %s that elapsed while paused kept due; the next tick fires it (late/catch-up) or logs the skip."), world.call(&job, "get", Args::new([text("name"), item(world, &job, &text("id")).await?])).await?, stored_next.clone()])).await?;
        } else {
            next_run_at = call(
                world,
                "cron.jobs:compute_next_run",
                Args::new([item(world, &job, &text("schedule")).await?]).with(
                    "timezone",
                    world
                        .call(&job, "get", Args::new([text("timezone")]))
                        .await?,
                ),
            )
            .await?;
        }
        let next_dt = if world.is_true(&next_run_at).await? {
            call(
                world,
                "cron.jobs:_parse_aware",
                Args::new([next_run_at.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if (equal(
            world,
            &world
                .call(
                    &item(world, &job, &text("schedule")).await?,
                    "get",
                    Args::new([text("kind")]),
                )
                .await?,
            &text("once"),
        )
        .await?)
            && (next_run_at.is_none()
                || (world.is_true(&skip_missed).await?
                    && !next_dt.is_none()
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.jobs:_instant_at_or_before",
                                Args::new([
                                    next_dt.clone(),
                                    call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?))
        {
            let run_at = world
                .call(
                    &item(world, &job, &text("schedule")).await?,
                    "get",
                    Args::new([text("run_at"), text("unknown")]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Cannot resume: one-shot time ");
                        shown_1 += &shown(world, &run_at, ' ', "").await?;
                        shown_1.push_str(" is in the past (grace window: ");
                        shown_1 += &shown(
                            world,
                            &if world.is_true(&skip_missed).await? {
                                Val::Int(0)
                            } else {
                                world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("s) and will never fire.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "cron.jobs:update_job",
            Args::new([item(world, &job, &text("id")).await?, {
                let new_2 = NewDict::default();
                new_2.put(text("enabled"), Val::Bool(true));
                new_2.put(text("state"), text("scheduled"));
                new_2.put(text("paused_at"), Val::None);
                new_2.put(text("paused_reason"), Val::None);
                new_2.put(text("next_run_at"), next_run_at.clone());
                new_2
                    .all(
                        &if world.is_true(&skip_missed).await? {
                            {
                                let new_3 = NewDict::default();
                                new_3.put(
                                    world.look_up("cron.jobs:SKIP_MISSED_ON_RESUME").await?,
                                    Val::None,
                                );
                                new_3.put(
                                    world.look_up("cron.jobs:SKIP_MISSED_RESUMED_AT").await?,
                                    world
                                        .call(
                                            &call(world, "cron.jobs:_hermes_now", Args::default())
                                                .await?,
                                            "isoformat",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                                new_3.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_2.done()
            }]),
        )
        .await
    })
}

/// `cron.jobs:trigger_job`
fn trigger_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let extra_prompt = locals.take("extra_prompt");
        let job = call(
            world,
            "cron.jobs:resolve_job_ref",
            Args::new([job_id.clone()]),
        )
        .await?;
        if !world.is_true(&job).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(&call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()])).await?)
            .await?
        {
            let name = world
                .call(&job, "get", Args::new([text("name"), job_id.clone()]))
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Cannot run: job '");
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str("' is ");
                        shown_1 += &shown(
                            world,
                            &world.call(&job, "get", Args::new([text("state")])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(
                            " (terminal). Create a new occurrence with 'hermes cron resume ",
                        );
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(" --run-now' or '--at <ISO-8601>'.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let manual_run_at = world
            .call(
                &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        call(
            world,
            "cron.jobs:update_job",
            Args::new([item(world, &job, &text("id")).await?, {
                let new_2 = NewDict::default();
                new_2.put(text("enabled"), Val::Bool(true));
                new_2.put(text("state"), text("scheduled"));
                new_2.put(text("paused_at"), Val::None);
                new_2.put(text("paused_reason"), Val::None);
                new_2.put(text("next_run_at"), manual_run_at.clone());
                new_2.put(text("manual_run_at"), manual_run_at.clone());
                new_2.put(
                    world
                        .get(&world.look_up("cron.jobs:extra_fire").await?, "RESTORE_KEY")
                        .await?,
                    world
                        .call(
                            &world.look_up("cron.jobs:extra_fire").await?,
                            "restore_target",
                            Args::new([job.clone()]),
                        )
                        .await?,
                );
                new_2.put(text("manual_run_prompt"), {
                    let first_3 = extra_prompt.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                });
                new_2
                    .all(
                        &if world
                            .is_true(
                                &world
                                    .call(
                                        &job,
                                        "get",
                                        Args::new([world
                                            .look_up("cron.jobs:SKIP_MISSED_ON_RESUME")
                                            .await?]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            {
                                let new_4 = NewDict::default();
                                new_4.put(
                                    world.look_up("cron.jobs:SKIP_MISSED_ON_RESUME").await?,
                                    Val::None,
                                );
                                new_4.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_2.done()
            }]),
        )
        .await
    })
}

/// `cron.jobs:rearm_oneshot`
fn rearm_oneshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let run_at = locals.shared("run_at");
        let job_ref = call(
            world,
            "cron.jobs:resolve_job_ref",
            Args::new([job_id.clone()]),
        )
        .await?;
        if !world.is_true(&job_ref).await? {
            return Ok(Val::None);
        }
        if world
            .is_instance(&run_at.get(), &world.look_up("cron.jobs:datetime").await?)
            .await?
        {
            run_at.set(
                world
                    .call(&run_at.get(), "isoformat", Args::default())
                    .await?,
            );
        }
        let parsed_schedule = Shared::of(
            call(
                world,
                "cron.jobs:parse_schedule",
                Args::new([call(world, "builtins:str", Args::new([run_at.get()])).await?])
                    .with("timezone", job_ref.clone()),
            )
            .await?,
        );
        if !equal(
            world,
            &world
                .call(&parsed_schedule.get(), "get", Args::new([text("kind")]))
                .await?,
            &text("once"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([world.look_up("cron.jobs:_REARM_RECURRING_ERROR").await?]),
                )
                .await?,
            )
            .await);
        }
        let next_run_at = Shared::of(
            call(
                world,
                "cron.jobs:compute_next_run",
                Args::new([parsed_schedule.get()]).with(
                    "timezone",
                    world
                        .call(&job_ref, "get", Args::new([text("timezone")]))
                        .await?,
                ),
            )
            .await?,
        );
        if next_run_at.get().is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "cron.jobs:_oneshot_past_grace_error",
                    Args::new([{
                        let first_1 = world
                            .call(&parsed_schedule.get(), "get", Args::new([text("run_at")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            run_at.get()
                        }
                    }]),
                )
                .await?,
            )
            .await);
        }
        let apply = world.closure(
            "cron.jobs:rearm_oneshot.<locals>.apply",
            &[],
            rearm_oneshot_apply,
            vec![
                Param {
                    name: "jobs",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_i",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("next_run_at", &next_run_at),
                ("parsed_schedule", &parsed_schedule),
                ("run_at", &run_at),
            ],
        );
        call(
            world,
            "cron.jobs:_with_job",
            Args::new([item(world, &job_ref, &text("id")).await?, apply.clone()]),
        )
        .await
    })
}

/// `cron.jobs:rearm_oneshot.<locals>.apply`
fn rearm_oneshot_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let job = locals.take("job");
        let next_run_at = locals.shared("next_run_at");
        let parsed_schedule = locals.shared("parsed_schedule");
        let run_at = locals.shared("run_at");
        let now = call(world, "cron.jobs:_hermes_now", Args::default()).await?;
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_claim_is_live",
                    Args::new([
                        world
                            .call(&job, "get", Args::new([text("run_claim")]))
                            .await?,
                        now.clone(),
                        call(
                            world,
                            "cron.jobs:_oneshot_run_claim_ttl_seconds",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Cannot re-arm one-shot over a live run claim.")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_claim_is_live",
                    Args::new([
                        world
                            .call(&job, "get", Args::new([text("fire_claim")]))
                            .await?,
                        now.clone(),
                        world.look_up("cron.jobs:FIRE_CLAIM_TTL_SECONDS").await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Cannot re-arm one-shot over a live fire claim.")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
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
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([world.look_up("cron.jobs:_REARM_RECURRING_ERROR").await?]),
                )
                .await?,
            )
            .await);
        }
        let repeat = {
            let first_1 = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        put_item(world, &repeat, &text("completed"), Val::Int(0)).await?;
        world
            .call(
                &job,
                "update",
                Args::default()
                    .with("schedule", parsed_schedule.get())
                    .with(
                        "schedule_display",
                        world
                            .call(
                                &parsed_schedule.get(),
                                "get",
                                Args::new([
                                    text("display"),
                                    call(world, "builtins:str", Args::new([run_at.get()])).await?,
                                ]),
                            )
                            .await?,
                    )
                    .with("repeat", repeat.clone())
                    .with("run_claim", Val::None)
                    .with("fire_claim", Val::None),
            )
            .await?;
        call(
            world,
            "cron.jobs:_activate_job_record",
            Args::new([job.clone()]),
        )
        .await?;
        put_item(world, &job, &text("next_run_at"), next_run_at.get()).await?;
        call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
        call(
            world,
            "cron.jobs:_normalize_job_record",
            Args::new([job.clone()]),
        )
        .await
    })
}

/// `cron.jobs:remove_job`
fn remove_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let job = call(
            world,
            "cron.jobs:resolve_job_ref",
            Args::new([job_id.clone()]),
        )
        .await?;
        if !world.is_true(&job).await? {
            return Ok(Val::Bool(false));
        }
        let canonical_id = item(world, &job, &text("id")).await?;
        let scope_1 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut jobs = call(world, "cron.jobs:load_jobs", Args::default()).await?;
            let original_len = call(world, "builtins:len", Args::new([jobs.clone()])).await?;
            jobs = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &jobs).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let j = thing_5;
                    if !(!equal(world, &item(world, &j, &text("id")).await?, &canonical_id).await?)
                    {
                        continue;
                    }
                    all_3.push(j.clone());
                }
                all_3
            });
            if equal(
                world,
                &call(world, "builtins:len", Args::new([jobs.clone()])).await?,
                &original_len,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let job_output_dir = call(
                world,
                "cron.jobs:_job_output_dir",
                Args::new([canonical_id.clone()]),
            )
            .await?;
            call(
                world,
                "cron.jobs:save_jobs",
                Args::new([jobs.clone()])
                    .with("removed_ids", set(world, vec![canonical_id.clone()]).await?),
            )
            .await?;
            let marker = world
                .call(
                    &world.look_up("cron.jobs:_self_removal_delivery").await?,
                    "get",
                    Args::default(),
                )
                .await?;
            if !marker.is_none()
                && (equal(world, &world.get(&marker, "job_id").await?, &canonical_id).await?)
            {
                world.set(&marker, "removed", Val::Bool(true)).await?;
            } else {
                call(
                    world,
                    "cron.jobs:cancel_job_run",
                    Args::new([canonical_id.clone()])
                        .with("reason", text("job removed while running")),
                )
                .await?;
            }
            if world
                .is_true(
                    &world
                        .call(&job_output_dir, "exists", Args::default())
                        .await?,
                )
                .await?
            {
                call(world, "shutil:rmtree", Args::new([job_output_dir.clone()])).await?;
            }
            let mut done_6 = block(async {
                let clear_notepad = world.look_up("cron.notepad:clear_notepad").await?;
                world
                    .call(
                        &clear_notepad,
                        "__call__",
                        Args::new([canonical_id.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:logger").await?,
                                "debug",
                                Args::new([
                                    text("Failed to clear notepad for removed job %s"),
                                    canonical_id.clone(),
                                ])
                                .with("exc_info", error_7.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let fence_key = {
                let mut shown_8 = String::new();
                shown_8 += &shown(
                    world,
                    &world
                        .call(
                            &world
                                .get(
                                    &call(world, "cron.jobs:_current_cron_store", Args::default())
                                        .await?,
                                    "cron_dir",
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str("::");
                shown_8 += &shown(world, &canonical_id, ' ', "").await?;
                Val::from(shown_8)
            };
            let scope_9 = world.look_up("cron.jobs:_fire_fence_locks_guard").await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                world
                    .call(
                        &world.look_up("cron.jobs:_fire_fence_locks").await?,
                        "pop",
                        Args::new([fence_key.clone(), Val::None]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:mark_job_run`
fn mark_job_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.shared("job_id");
        let success = locals.shared("success");
        let error = locals.shared("error");
        let delivery_error = locals.shared("delivery_error");
        let status = locals.shared("status");
        let expected_fire_owner = locals.shared("expected_fire_owner");
        let execution_id = locals.shared("execution_id");
        let model_unreachable = locals.shared("model_unreachable");
        let storage_busy = locals.shared("storage_busy");
        let ladder_rung = locals.shared("ladder_rung");
        let quota_hold_seconds = locals.shared("quota_hold_seconds");
        let recover_consumed_fire = locals.shared("recover_consumed_fire");
        let silent = locals.shared("silent");
        let apply = Shared::of(world.closure(
            "cron.jobs:mark_job_run.<locals>.apply",
            &[],
            mark_job_run_apply,
            vec![
                Param {
                    name: "jobs",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_i",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("delivery_error", &delivery_error),
                ("error", &error),
                ("execution_id", &execution_id),
                ("expected_fire_owner", &expected_fire_owner),
                ("job_id", &job_id),
                ("ladder_rung", &ladder_rung),
                ("model_unreachable", &model_unreachable),
                ("quota_hold_seconds", &quota_hold_seconds),
                ("recover_consumed_fire", &recover_consumed_fire),
                ("silent", &silent),
                ("status", &status),
                ("storage_busy", &storage_busy),
                ("success", &success),
            ],
        ));
        let locked = world.closure(
            "cron.jobs:mark_job_run.<locals>.locked",
            &[],
            mark_job_run_locked,
            vec![],
            &[("apply", &apply), ("job_id", &job_id)],
        );
        call(
            world,
            "cron.jobs:_under_fire_fence",
            Args::new([job_id.get(), locked.clone()]),
        )
        .await
    })
}

/// `cron.jobs:mark_job_run.<locals>.apply`
fn mark_job_run_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let job = locals.take("job");
        let delivery_error = locals.shared("delivery_error");
        let error = locals.shared("error");
        let execution_id = locals.shared("execution_id");
        let expected_fire_owner = locals.shared("expected_fire_owner");
        let job_id = locals.shared("job_id");
        let ladder_rung = locals.shared("ladder_rung");
        let model_unreachable = locals.shared("model_unreachable");
        let quota_hold_seconds = locals.shared("quota_hold_seconds");
        let recover_consumed_fire = locals.shared("recover_consumed_fire");
        let silent = locals.shared("silent");
        let status = locals.shared("status");
        let storage_busy = locals.shared("storage_busy");
        let success = locals.shared("success");
        if !execution_id.get().is_none()
            && (contains(
                world,
                &world
                    .call(
                        &job,
                        "get",
                        Args::new([text("canonical_completions"), list(vec![])]),
                    )
                    .await?,
                &execution_id.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if !expected_fire_owner.get().is_none() {
            let claim = world
                .call(&job, "get", Args::new([text("fire_claim")]))
                .await?;
            if !(world
                .is_instance(&claim, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &world.call(&claim, "get", Args::new([text("by")])).await?,
                    &expected_fire_owner.get(),
                )
                .await?)
            {
                world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("mark_job_run: job_id %s fire claim owner changed; discarding stale completion"), job_id.get()])).await?;
                return Ok(Val::Bool(false));
            }
        }
        let now = world
            .call(
                &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let extra = world
            .call(
                &world.look_up("cron.jobs:extra_fire").await?,
                "is_extra",
                Args::new([job.clone()]),
            )
            .await?;
        let held = if world.is_true(&extra).await? {
            world
                .call(
                    &world.look_up("cron.jobs:extra_fire").await?,
                    "held_markers",
                    Args::new([job.clone()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        call(
            world,
            "cron.jobs:_record_run_outcome",
            Args::new([
                job.clone(),
                success.get(),
                error.get(),
                delivery_error.get(),
                status.get(),
                now.clone(),
            ])
            .with("silent", silent.get()),
        )
        .await?;
        world
            .call(&job, "update", Args::new([held.clone()]))
            .await?;
        if !execution_id.get().is_none() {
            let live = world
                .look_up("cron.scheduler_authority:replayable_completions")
                .await?;
            put_item(
                world,
                &job,
                &text("canonical_completions"),
                list({
                    let mut all_1 = Vec::new();
                    all_1.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &live,
                                        "__call__",
                                        Args::new([
                                            job_id.get(),
                                            world
                                                .call(
                                                    &job,
                                                    "get",
                                                    Args::new([text("canonical_completions")]),
                                                )
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_1.push(execution_id.get());
                    all_1
                }),
            )
            .await?;
        }
        if world.is_true(&extra).await? {
            world
                .call(
                    &world.look_up("cron.jobs:extra_fire").await?,
                    "settle",
                    Args::new([job.clone(), now.clone()]),
                )
                .await?;
        } else {
            call(
                world,
                "cron.jobs:_advance_after_run",
                Args::new([job.clone(), now.clone()]).with("ladder_rung", ladder_rung.get()),
            )
            .await?;
        }
        let quota_hold = world.look_up("cron.quota_hold").await?;
        let clear_state = world.look_up("cron.unreachable_retry:clear_state").await?;
        let plan_retry = world.look_up("cron.unreachable_retry:plan_retry").await?;
        if !world.is_true(&success.get()).await?
            && (world.is_true(&model_unreachable.get()).await?
                || world.is_true(&storage_busy.get()).await?)
            && !(world
                .is_true(&call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()])).await?)
                .await?)
        {
            world
                .call(
                    &plan_retry,
                    "__call__",
                    Args::new([job.clone()]).with(
                        "cause",
                        if world.is_true(&storage_busy.get()).await? {
                            text("storage_busy")
                        } else {
                            text("model_unreachable")
                        },
                    ),
                )
                .await?;
        } else {
            world
                .call(&clear_state, "__call__", Args::new([job.clone()]))
                .await?;
        }
        if !world.is_true(&success.get()).await?
            && world.is_true(&quota_hold_seconds.get()).await?
            && !(world
                .is_true(&call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()])).await?)
                .await?)
        {
            world
                .call(
                    &quota_hold,
                    "plan_hold",
                    Args::new([job.clone(), quota_hold_seconds.get()])
                        .with("recover_consumed_fire", recover_consumed_fire.get()),
                )
                .await?;
        } else {
            world
                .call(&quota_hold, "clear_state", Args::new([job.clone()]))
                .await?;
        }
        let mut each_2 = Each::of(world, &jobs).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let stored_job = thing_3;
            world
                .call(
                    &world.look_up("cron.jobs:jobs_error_text").await?,
                    "scrub_retained_stamps",
                    Args::new([stored_job.clone()]),
                )
                .await?;
        }
        call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.jobs:mark_job_run.<locals>.locked`
fn mark_job_run_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let apply = locals.shared("apply");
        let job_id = locals.shared("job_id");
        let found = call(
            world,
            "cron.jobs:_with_job",
            Args::new([job_id.get(), apply.get()])
                .with("missing", world.look_up("cron.jobs:_MISSING").await?),
        )
        .await?;
        if is_same(&found, &world.look_up("cron.jobs:_MISSING").await?) {
            world
                .call(
                    &world.look_up("cron.jobs:logger").await?,
                    "warning",
                    Args::new([
                        text("mark_job_run: job_id %s not found, skipping save"),
                        job_id.get(),
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        Ok(found.clone())
    })
}

/// `cron.jobs:claim_dispatch`
fn claim_dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.shared("job_id");
        let apply = world.closure(
            "cron.jobs:claim_dispatch.<locals>.apply",
            &[],
            claim_dispatch_apply,
            vec![
                Param {
                    name: "jobs",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "i",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
            ],
            &[("job_id", &job_id)],
        );
        let claimed = call(
            world,
            "cron.jobs:_with_job",
            Args::new([job_id.get(), apply.clone()])
                .with("missing", world.look_up("cron.jobs:_MISSING").await?),
        )
        .await?;
        if is_same(&claimed, &world.look_up("cron.jobs:_MISSING").await?) {
            world.call(&world.look_up("cron.jobs:logger").await?, "debug", Args::new([text("claim_dispatch: job_id %s not in store — proceeding without claim (handed-in job dict; nothing to persist a claim against)"), job_id.get()])).await?;
            return Ok(Val::Bool(true));
        }
        Ok(claimed.clone())
    })
}

/// `cron.jobs:claim_dispatch.<locals>.apply`
fn claim_dispatch_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let i = locals.take("i");
        let job = locals.take("job");
        let job_id = locals.shared("job_id");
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
        if (!equal(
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
        .await?)
            || times.is_none()
            || (ordered(world, &times, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("cron.jobs:extra_fire").await?,
                        "is_extra",
                        Args::new([job.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let completed = world
            .call(&repeat, "get", Args::new([text("completed"), Val::Int(0)]))
            .await?;
        let label = world
            .call(
                &job,
                "get",
                Args::new([
                    text("name"),
                    world
                        .call(&job, "get", Args::new([text("id"), text("?")]))
                        .await?,
                ]),
            )
            .await?;
        if ordered(world, &completed, &times, std::cmp::Ordering::is_ge).await? {
            if !world
                .call(&job, "get", Args::new([text("last_run_at")]))
                .await?
                .is_none()
            {
                call(
                    world,
                    "cron.jobs:_complete_job_record",
                    Args::new([job.clone()]),
                )
                .await?;
                call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
                world
                    .call(
                        &world.look_up("cron.jobs:logger").await?,
                        "info",
                        Args::new([
                            text("Job '%s': dispatch limit reached (%d/%d) — marking completed"),
                            label.clone(),
                            completed.clone(),
                            times.clone(),
                        ]),
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
            world.call(&jobs, "pop", Args::new([i.clone()])).await?;
            call(
                world,
                "cron.jobs:save_jobs",
                Args::new([jobs.clone()])
                    .with("removed_ids", set(world, vec![job_id.get()]).await?),
            )
            .await?;
            let write_wedged = world
                .look_up("cron.jobs_oneshot_diagnostics:write_wedged")
                .await?;
            world
                .call(&write_wedged, "__call__", Args::new([job.clone()]))
                .await?;
            world
                .call(
                    &world.look_up("cron.jobs:logger").await?,
                    "info",
                    Args::new([
                        text("Job '%s': dispatch limit reached (%d/%d) — removing"),
                        label.clone(),
                        completed.clone(),
                        times.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        put_item(
            world,
            &repeat,
            &text("completed"),
            op(world, Op::Add, &completed, &Val::Int(1)).await?,
        )
        .await?;
        call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
        world
            .call(
                &world.look_up("cron.jobs:logger").await?,
                "debug",
                Args::new([
                    text("Job '%s': claimed dispatch %d/%d"),
                    label.clone(),
                    item(world, &repeat, &text("completed")).await?,
                    times.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.jobs:advance_next_runs`
fn advance_next_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_ids = locals.take("job_ids");
        let ids = call(world, "builtins:set", Args::new([job_ids.clone()])).await?;
        if !world.is_true(&ids).await? {
            return Ok(Val::Int(0));
        }
        let scope_1 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let jobs = call(world, "cron.jobs:load_jobs", Args::default()).await?;
            let now = world
                .call(
                    &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                    "isoformat",
                    Args::default(),
                )
                .await?;
            let mut advanced = Val::Int(0);
            let mut each_3 = Each::of(world, &jobs).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let job = thing_4;
                if (!contains(world, &ids, &item(world, &job, &text("id")).await?).await?)
                    || (world
                        .is_true(
                            &call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()]))
                                .await?,
                        )
                        .await?
                        && !(world
                            .is_true(
                                &call(
                                    world,
                                    "cron.jobs:_is_recoverable_error_job",
                                    Args::new([job.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                    || (!contains(
                        world,
                        &set(world, vec![text("cron"), text("interval")]).await?,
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
                    )
                    .await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("cron.jobs:extra_fire").await?,
                                    "queued",
                                    Args::new([job.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
                let new_next = call(
                    world,
                    "cron.jobs:compute_next_run",
                    Args::new([item(world, &job, &text("schedule")).await?, now.clone()]).with(
                        "timezone",
                        world
                            .call(&job, "get", Args::new([text("timezone")]))
                            .await?,
                    ),
                )
                .await?;
                if world.is_true(&new_next).await?
                    && (!equal(
                        world,
                        &new_next,
                        &world
                            .call(&job, "get", Args::new([text("next_run_at")]))
                            .await?,
                    )
                    .await?)
                {
                    put_item(world, &job, &text("next_run_at"), new_next.clone()).await?;
                    advanced = change(world, Op::Add, &advanced, &Val::Int(1)).await?;
                }
            }
            if world.is_true(&advanced).await? {
                call(world, "cron.jobs:save_jobs", Args::new([jobs.clone()])).await?;
            }
            return Ok(Flow::Return(advanced.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:advance_next_run`
fn advance_next_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "cron.jobs:advance_next_runs",
                    Args::new([list(vec![job_id.clone()])]),
                )
                .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:get_due_jobs`
fn get_due_jobs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(world, "cron.jobs:_get_due_jobs_locked", Args::default()).await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.jobs:self_removal_delivery_scope",
        self_removal_delivery_scope
    ),
    code!(
        "cron.jobs:self_removal_delivery_allowed",
        self_removal_delivery_allowed
    ),
    code!("cron.jobs:fire_claim_fence", fire_claim_fence),
    code!("cron.jobs:job_payload_is_empty", job_payload_is_empty),
    code!("cron.jobs:is_job_runnable", is_job_runnable),
    code!("cron.jobs:effective_job_state", effective_job_state),
    code!("cron.jobs:is_terminal_job", is_terminal_job),
    code!("cron.jobs:ensure_dirs", ensure_dirs),
    code!("cron.jobs:normalize_repeat_value", normalize_repeat_value),
    code!("cron.jobs:parse_duration", parse_duration),
    code!("cron.jobs:parse_schedule", parse_schedule),
    code!("cron.jobs:compute_next_run", compute_next_run),
    code!(
        "cron.jobs:ticker_heartbeat_writer_alive",
        ticker_heartbeat_writer_alive
    ),
    code!(
        "cron.jobs:get_ticker_heartbeat_age",
        get_ticker_heartbeat_age
    ),
    code!("cron.jobs:get_ticker_success_age", get_ticker_success_age),
    code!("cron.jobs:record_ticker_error", record_ticker_error),
    code!("cron.jobs:load_jobs", load_jobs),
    code!("cron.jobs:save_jobs", save_jobs),
    code!("cron.jobs:get_job", get_job),
    code!("cron.jobs:update_job", update_job),
    code!("cron.jobs:pause_job", pause_job),
    code!("cron.jobs:resume_job", resume_job),
    code!("cron.jobs:trigger_job", trigger_job),
    code!("cron.jobs:rearm_oneshot", rearm_oneshot),
    code!("cron.jobs:remove_job", remove_job),
    code!("cron.jobs:mark_job_run", mark_job_run),
    code!("cron.jobs:claim_dispatch", claim_dispatch),
    code!("cron.jobs:advance_next_runs", advance_next_runs),
    code!("cron.jobs:advance_next_run", advance_next_run),
    code!("cron.jobs:get_due_jobs", get_due_jobs),
];
