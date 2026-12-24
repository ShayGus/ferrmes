//! `cron.occurrences` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.occurrences:_spread_salt`
fn spread_salt(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_cron_store = world.look_up("cron.jobs:_current_cron_store").await?;
        let path = op(
            world,
            Op::Div,
            &world
                .get(
                    &world
                        .call(&current_cron_store, "__call__", Args::default())
                        .await?,
                    "cron_dir",
                )
                .await?,
            &text("spread_salt"),
        )
        .await?;
        let mut done_1 = block(async {
            let fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &world.look_up("os:O_WRONLY").await?,
                            &world.look_up("os:O_CREAT").await?,
                        )
                        .await?,
                        &world.look_up("os:O_EXCL").await?,
                    )
                    .await?,
                    Val::Int(384),
                ]),
            )
            .await?;
            let scope_2 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                world
                    .call(
                        &fh,
                        "write",
                        Args::new([
                            call(world, "secrets:token_hex", Args::new([Val::Int(16)])).await?
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:FileExistsError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut done_6 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &path,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.occurrences:_spread_grace_seconds`
fn spread_grace_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let schedule = locals.take("schedule");
        let grace_minutes = locals.take("grace_minutes");
        let raw_instant = locals.take("raw_instant");
        let instant_iso = locals.take("instant_iso");
        let jobs = world.look_up("cron.jobs").await?;
        let jobs_time = world.look_up("cron.jobs_time").await?;
        let override_ = world
            .call(
                &jobs_time,
                "grace_seconds_override",
                Args::new([grace_minutes.clone()]),
            )
            .await?;
        if !override_.is_none() {
            return call(
                world,
                "builtins:max",
                Args::new([
                    override_.clone(),
                    world.get(&jobs, "_MIN_GRACE_SECONDS").await?,
                ]),
            )
            .await;
        }
        let expr = if world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&schedule, "get", Args::new([text("expr")]))
                .await?
        } else {
            Val::None
        };
        if world.is_true(&expr).await?
            && world
                .is_true(
                    &world
                        .call(&jobs, "_ensure_croniter", Args::default())
                        .await?,
                )
                .await?
            && (!world.get(&jobs, "croniter").await?.is_none())
        {
            let mut done_1 = block(async {
                let mut anchor = if world
                    .is_instance(&raw_instant, &world.name("builtins:str")?)
                    .await?
                {
                    world
                        .call(&jobs, "_parse_aware", Args::new([raw_instant.clone()]))
                        .await?
                } else {
                    Val::None
                };
                if anchor.is_none() {
                    anchor = world
                        .call(
                            &world.look_up("cron.occurrences:datetime").await?,
                            "fromisoformat",
                            Args::new([instant_iso.clone()]),
                        )
                        .await?;
                }
                let zone = world
                    .call(&jobs_time, "zone_for_job", Args::new([job.clone()]))
                    .await?;
                if !zone.is_none() {
                    anchor = world
                        .call(&anchor, "astimezone", Args::new([zone.clone()]))
                        .await?;
                }
                let next_slot = world
                    .call(
                        &world
                            .call(&jobs, "croniter", Args::new([expr.clone(), anchor.clone()]))
                            .await?,
                        "get_next",
                        Args::new([world.look_up("cron.occurrences:datetime").await?]),
                    )
                    .await?;
                let gap = world
                    .call(
                        &op(
                            world,
                            Op::Sub,
                            &world
                                .call(
                                    &next_slot,
                                    "astimezone",
                                    Args::new([world.look_up("cron.occurrences:UTC").await?]),
                                )
                                .await?,
                            &world
                                .call(
                                    &anchor,
                                    "astimezone",
                                    Args::new([world.look_up("cron.occurrences:UTC").await?]),
                                )
                                .await?,
                        )
                        .await?,
                        "total_seconds",
                        Args::default(),
                    )
                    .await?;
                if ordered(world, &gap, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                world.get(&jobs, "_MIN_GRACE_SECONDS").await?,
                                call(
                                    world,
                                    "builtins:min",
                                    Args::new([
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([
                                                op(world, Op::Div, &gap, &Val::Int(2)).await?
                                            ]),
                                        )
                                        .await?,
                                        world.get(&jobs, "_MAX_GRACE_SECONDS").await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    ));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:KeyError")?,
                        world.name("builtins:OverflowError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("cron.occurrences:logger").await?,
                                "debug",
                                Args::new([
                                    text("Falling back to cached cadence for expr %r"),
                                    expr.clone(),
                                ])
                                .with("exc_info", error_2.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &jobs,
                "_compute_grace_seconds",
                Args::new([schedule.clone(), grace_minutes.clone()]),
            )
            .await
    })
}

/// `cron.occurrences:spread_offset_seconds`
fn spread_offset_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut instant = locals.take("instant");
        let raw_instant = instant.clone();
        instant = call(
            world,
            "cron.occurrences:scheduled_instant",
            Args::new([instant.clone()]),
        )
        .await?;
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
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("jitter_seconds")]))
                    .await?,
            )
            .await?)
            || instant.is_none()
            || (!equal(
                world,
                &world
                    .call(&schedule, "get", Args::new([text("kind")]))
                    .await?,
                &text("cron"),
            )
            .await?)
            || (equal(
                world,
                &world
                    .call(&job, "get", Args::new([text("manual_run_at")]))
                    .await?,
                &world
                    .call(&job, "get", Args::new([text("next_run_at")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let cap = op(
            world,
            Op::Sub,
            &call(
                world,
                "cron.occurrences:_spread_grace_seconds",
                Args::new([
                    job.clone(),
                    schedule.clone(),
                    world
                        .call(&job, "get", Args::new([text("grace_minutes")]))
                        .await?,
                    raw_instant.clone(),
                    instant.clone(),
                ]),
            )
            .await?,
            &world
                .look_up("cron.occurrences:_SPREAD_TICK_SLACK_SECONDS")
                .await?,
        )
        .await?;
        let bound = call(
            world,
            "builtins:min",
            Args::new([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &job, &text("jitter_seconds")).await?]),
                )
                .await?,
                call(world, "builtins:max", Args::new([Val::Int(0), cap.clone()])).await?,
            ]),
        )
        .await?;
        let key = world
            .call(
                &{
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &call(world, "cron.occurrences:_spread_salt", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("|");
                    shown_2 +=
                        &shown(world, &item(world, &job, &text("id")).await?, ' ', "").await?;
                    shown_2.push_str("|");
                    shown_2 += &shown(world, &instant, ' ', "").await?;
                    Val::from(shown_2)
                },
                "encode",
                Args::default(),
            )
            .await?;
        op(
            world,
            Op::Mod,
            &world
                .call(
                    &world.name("builtins:int")?,
                    "from_bytes",
                    Args::new([
                        item(
                            world,
                            &world
                                .call(
                                    &call(world, "hashlib:sha256", Args::new([key.clone()]))
                                        .await?,
                                    "digest",
                                    Args::default(),
                                )
                                .await?,
                            &slice(world, Val::None, Val::Int(8), Val::None).await?,
                        )
                        .await?,
                        text("big"),
                    ]),
                )
                .await?,
            &op(world, Op::Add, &bound, &Val::Int(1)).await?,
        )
        .await
    })
}

/// `cron.occurrences:spread_holds`
fn spread_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let due_at = locals.take("due_at");
        let now = locals.take("now");
        let elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
        let offset = call(
            world,
            "cron.occurrences:spread_offset_seconds",
            Args::new([
                job.clone(),
                world
                    .call(&job, "get", Args::new([text("next_run_at")]))
                    .await?,
            ]),
        )
        .await?;
        put_item(world, &job, &text("_spread_seconds"), offset.clone()).await?;
        Ok(Val::Bool(
            (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(
                    world,
                    &world
                        .call(
                            &elapsed_seconds,
                            "__call__",
                            Args::new([now.clone(), due_at.clone()]),
                        )
                        .await?,
                    &offset,
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        ))
    })
}

/// `cron.occurrences:pending_slot_stamp`
fn pending_slot_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let next_run = locals.take("next_run");
        let now = locals.take("now");
        let machine_id = world.look_up("cron.jobs:_machine_id").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("scheduled_at"), next_run.clone());
            new_1.put(
                text("at"),
                world.call(&now, "isoformat", Args::default()).await?,
            );
            new_1.put(
                text("by"),
                world.call(&machine_id, "__call__", Args::default()).await?,
            );
            new_1.done()
        })
    })
}

/// `cron.occurrences:unclaimed_pending_slot`
fn unclaimed_pending_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        let fire_claim_ttl_seconds = world
            .look_up("cron.constants:FIRE_CLAIM_TTL_SECONDS")
            .await?;
        let claim_is_live = world.look_up("cron.jobs:_claim_is_live").await?;
        let job_running_in_this_process = world
            .look_up("cron.jobs:_job_running_in_this_process")
            .await?;
        let machine_id = world.look_up("cron.jobs:_machine_id").await?;
        let pending = world
            .call(&job, "get", Args::new([text("pending_slot")]))
            .await?;
        if !(world
            .is_instance(&pending, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let slot = world
            .call(&pending, "get", Args::new([text("scheduled_at")]))
            .await?;
        if (!contains(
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
            || !(world
                .is_instance(&slot, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.look_up("cron.occurrences:datetime").await?,
                    "fromisoformat",
                    Args::new([slot.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        if world
            .is_true(
                &world
                    .call(
                        &job_running_in_this_process,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&job, "get", Args::new([text("id"), text("")]))
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if (!equal(
            world,
            &world.call(&pending, "get", Args::new([text("by")])).await?,
            &world.call(&machine_id, "__call__", Args::default()).await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &claim_is_live,
                            "__call__",
                            Args::new([
                                pending.clone(),
                                now.clone(),
                                fire_claim_ttl_seconds.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        Ok(slot.clone())
    })
}

/// `cron.occurrences:record_catch_up_occurrence`
fn record_catch_up_occurrence(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let write_marker = world.look_up("cron.jobs:_write_marker").await?;
        world
            .call(
                &write_marker,
                "__call__",
                Args::new([
                    text("catch_up_occurrences"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "cron.occurrences:get_catch_up_occurrence_count",
                                Args::default(),
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?]),
                    )
                    .await?,
                    text(".count_"),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.occurrences:_spread_salt", spread_salt),
    code!(
        "cron.occurrences:_spread_grace_seconds",
        spread_grace_seconds
    ),
    code!(
        "cron.occurrences:spread_offset_seconds",
        spread_offset_seconds
    ),
    code!("cron.occurrences:spread_holds", spread_holds),
    code!("cron.occurrences:pending_slot_stamp", pending_slot_stamp),
    code!(
        "cron.occurrences:unclaimed_pending_slot",
        unclaimed_pending_slot
    ),
    code!(
        "cron.occurrences:record_catch_up_occurrence",
        record_catch_up_occurrence
    ),
];
