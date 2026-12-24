//! `hermes_cli.cron` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cron:_normalize_skills`
fn normalize_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let single_skill = locals.take("single_skill");
        let skills = locals.take("skills");
        if skills.is_none() && single_skill.is_none() {
            return Ok(Val::None);
        }
        let normalized = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &if !skills.is_none() {
                call(world, "builtins:list", Args::new([skills.clone()])).await?
            } else {
                list(vec![single_skill.clone()])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            let text_ = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = item_.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&text_).await? && (!contains(world, &normalized, &text_).await?) {
                world
                    .call(&normalized, "append", Args::new([text_.clone()]))
                    .await?;
            }
        }
        Ok(normalized.clone())
    })
}

/// `hermes_cli.cron:_cron_api`
fn cron_api(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let cronjob_tool = world.look_up("tools.cronjob_tools:cronjob").await?;
        call(
            world,
            "json:loads",
            Args::new([world
                .call(
                    &cronjob_tool,
                    "__call__",
                    Args::default().all_named(&kwargs, world).await?,
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.cron:_active_cron_provider_name`
fn active_cron_provider_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let effective_cron_scheduler = world
                .look_up("cron.scheduler_provider:effective_cron_scheduler")
                .await?;
            return Ok(Flow::Return({
                let first_2 = world
                    .get(
                        &world
                            .call(&effective_cron_scheduler, "__call__", Args::default())
                            .await?,
                        "name",
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("builtin")
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("builtin")));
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

/// `hermes_cli.cron:_builtin_gateway_liveness`
fn builtin_gateway_liveness(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "hermes_cli.cron:_active_cron_provider_name",
                    Args::default(),
                )
                .await?,
                &text("builtin"),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let owner_is_sessions_only = world
                .look_up("gateway.run_sessions_only:owner_is_sessions_only")
                .await?;
            let sessions_only_active = world
                .look_up("gateway.run_sessions_only:sessions_only_active")
                .await?;
            let find_gateway_pids = world
                .look_up("hermes_cli.gateway:find_gateway_pids")
                .await?;
            let named_profile_served_by_running_multiplexer = world
                .look_up("hermes_cli.gateway:named_profile_served_by_running_multiplexer")
                .await?;
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let sessions_only = {
                let first_2 = world
                    .call(&sessions_only_active, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world
                        .call(
                            &owner_is_sessions_only,
                            "__call__",
                            Args::new([world
                                .call(&get_hermes_home, "__call__", Args::default())
                                .await?]),
                        )
                        .await?
                }
            };
            if !world.is_true(&sessions_only).await? {
                let scope_3 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    let is_gateway_runtime_lock_active = world
                        .look_up("gateway.status:is_gateway_runtime_lock_active")
                        .await?;
                    if world
                        .is_true(
                            &world
                                .call(&is_gateway_runtime_lock_active, "__call__", Args::default())
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                if world
                    .is_true(
                        &world
                            .call(&find_gateway_pids, "__call__", Args::default())
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            let get_ticker_heartbeat_age =
                world.look_up("cron.jobs:get_ticker_heartbeat_age").await?;
            let ticker_heartbeat_writer_alive = world
                .look_up("cron.jobs:ticker_heartbeat_writer_alive")
                .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.cron:_ticker_age_is_fresh",
                        Args::new([world
                            .call(&get_ticker_heartbeat_age, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return({
                let first_5 = {
                    let first_6 = Val::Bool(!world.is_true(&sessions_only).await?);
                    if world.is_true(&first_6).await? {
                        world
                            .call(
                                &named_profile_served_by_running_multiplexer,
                                "__call__",
                                Args::default(),
                            )
                            .await?
                    } else {
                        first_6
                    }
                };
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    world
                        .call(&ticker_heartbeat_writer_alive, "__call__", Args::default())
                        .await?
                }
            }));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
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

/// `hermes_cli.cron:_warn_if_gateway_not_running`
fn warn_if_gateway_not_running(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !matches!(
            call(
                world,
                "hermes_cli.cron:_builtin_gateway_liveness",
                Args::default()
            )
            .await?,
            Val::Bool(false)
        ) {
            return Ok(Val::None);
        }
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("  ⚠  Scheduler is not ready for profile '");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(&get_active_profile_name, "__call__", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("': no gateway serves it and no fresh ticker heartbeat.");
                        Val::from(shown_1)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:print", Args::new([call(world, "hermes_cli.cron:color", Args::new([text("     If no gateway is running: hermes gateway install\n                    sudo hermes gateway install --system  # Linux servers\n     Check status:  hermes cron status"), world.get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM").await?])).await?])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_format_lateness`
fn format_lateness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut seconds = locals.take("seconds");
        let mut done_1 = block(async {
            seconds = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:int", Args::new([seconds.clone()])).await?,
                ]),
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
                    return Ok(Flow::Return(text("?")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &seconds, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &seconds, ' ', "").await?;
                shown_3.push_str("s");
                Val::from(shown_3)
            });
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([seconds.clone(), Val::Int(60)]),
            )
            .await?,
        )
        .await?;
        let mut minutes = part_4;
        let _unused = part_5;
        let [part_6, part_7] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([minutes.clone(), Val::Int(60)]),
            )
            .await?,
        )
        .await?;
        let mut hours = part_6;
        minutes = part_7;
        let [part_8, part_9] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([hours.clone(), Val::Int(24)]),
            )
            .await?,
        )
        .await?;
        let days = part_8;
        hours = part_9;
        let parts = list(vec![
            Val::tuple([days.clone(), text("d")]),
            Val::tuple([hours.clone(), text("h")]),
            Val::tuple([
                if !world.is_true(&days).await? {
                    minutes.clone()
                } else {
                    Val::Int(0)
                },
                text("m"),
            ]),
        ]);
        Ok({
            let first_10 = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_11 = Vec::new();
                        let mut each_12 = Each::of(world, &parts).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let [part_14, part_15] = unpack(world, &thing_13).await?;
                            let n = part_14;
                            let unit = part_15;
                            if !world.is_true(&n).await? {
                                continue;
                            }
                            all_11.push({
                                let mut shown_16 = String::new();
                                shown_16 += &shown(world, &n, ' ', "").await?;
                                shown_16 += &shown(world, &unit, ' ', "").await?;
                                Val::from(shown_16)
                            });
                        }
                        all_11
                    })]),
                )
                .await?;
            if world.is_true(&first_10).await? {
                first_10
            } else {
                text("0m")
            }
        })
    })
}

/// `hermes_cli.cron:_dispatch_kind_label`
fn dispatch_kind_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("catch_up"), text("catch-up after missed fire"));
                    new_1.put(text("late"), text("late"));
                    new_1.done()
                },
                "get",
                Args::new([kind.clone()]),
            )
            .await
    })
}

/// `hermes_cli.cron:_next_run_overdue_seconds`
fn next_run_overdue_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let next_run_at = locals.take("next_run_at");
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let now = world.look_up("hermes_time:now").await?;
        let dt = world
            .call(&parse_aware, "__call__", Args::new([next_run_at.clone()]))
            .await?;
        if dt.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &op(
                    world,
                    Op::Sub,
                    &world
                        .call(
                            &world.call(&now, "__call__", Args::default()).await?,
                            "astimezone",
                            Args::new([world.look_up("hermes_cli.cron:UTC").await?]),
                        )
                        .await?,
                    &world
                        .call(
                            &dt,
                            "astimezone",
                            Args::new([world.look_up("hermes_cli.cron:UTC").await?]),
                        )
                        .await?,
                )
                .await?,
                "total_seconds",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.cron:_effective_overdue_seconds`
fn effective_overdue_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let next_run_at = locals.take("next_run_at");
        let overdue_s = call(
            world,
            "hermes_cli.cron:_next_run_overdue_seconds",
            Args::new([next_run_at.clone()]),
        )
        .await?;
        if overdue_s.is_none() || job.is_none() {
            return Ok(overdue_s.clone());
        }
        let spread_offset_seconds = world
            .look_up("cron.occurrences:spread_offset_seconds")
            .await?;
        op(
            world,
            Op::Sub,
            &overdue_s,
            &world
                .call(
                    &spread_offset_seconds,
                    "__call__",
                    Args::new([job.clone(), next_run_at.clone()]),
                )
                .await?,
        )
        .await
    })
}

/// `hermes_cli.cron:_next_run_row`
fn next_run_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let stamp = world
            .call(&job, "get", Args::new([text("next_run_at"), text("?")]))
            .await?;
        let overdue_s = call(
            world,
            "hermes_cli.cron:_effective_overdue_seconds",
            Args::new([job.clone(), stamp.clone()]),
        )
        .await?;
        if overdue_s.is_none()
            || (ordered(
                world,
                &overdue_s,
                &world
                    .look_up("hermes_cli.cron:_OVERDUE_GRACE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                        .await?,
                )
                .await?)
            || (contains(
                world,
                &set(world, vec![text("paused"), text("completed")]).await?,
                &world.call(&job, "get", Args::new([text("state")])).await?,
            )
            .await?)
        {
            return Ok(Val::tuple([text("Next run"), stamp.clone()]));
        }
        Ok(Val::tuple([
            text("Overdue"),
            call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &stamp, ' ', "").await?;
                        shown_1.push_str("  (");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_format_lateness",
                                Args::new([overdue_s.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1
                            .push_str(" ago — the job has not fired; is the scheduler running?)");
                        Val::from(shown_1)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.cron:_dispatch_display`
fn dispatch_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dispatch = locals.take("dispatch");
        if !(world
            .is_instance(&dispatch, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple([text("scheduled_at"), text("dispatched_at"), text("kind")]),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        all_1.push(world.call(&dispatch, "get", Args::new([k.clone()])).await?);
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let scheduled = part_4;
        let actual = part_5;
        let kind = part_6;
        if !world.is_true(&scheduled).await?
            || !world.is_true(&actual).await?
            || !world.is_true(&kind).await?
        {
            return Ok(Val::None);
        }
        let lateness = call(
            world,
            "hermes_cli.cron:_format_lateness",
            Args::new([world
                .call(
                    &dispatch,
                    "get",
                    Args::new([text("lateness_seconds"), Val::Int(0)]),
                )
                .await?]),
        )
        .await?;
        if equal(world, &kind, &text("on_time")).await? {
            return call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str("on time (scheduled ");
                        shown_7 += &shown(world, &scheduled, ' ', "").await?;
                        shown_7.push_str(")");
                        Val::from(shown_7)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                        .await?,
                ]),
            )
            .await;
        }
        let label = {
            let first_8 = call(
                world,
                "hermes_cli.cron:_dispatch_kind_label",
                Args::new([kind.clone()]),
            )
            .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                text("late")
            }
        };
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("⚠ ");
                            shown_9 += &shown(world, &label, ' ', "").await?;
                            shown_9.push_str(": ");
                            Val::from(shown_9)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?,
                &{
                    let mut shown_10 = String::new();
                    shown_10.push_str("scheduled ");
                    shown_10 += &shown(world, &scheduled, ' ', "").await?;
                    shown_10.push_str(", ran ");
                    shown_10 += &shown(world, &actual, ' ', "").await?;
                    shown_10.push_str(" ");
                    Val::from(shown_10)
                },
            )
            .await?,
            &call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_11 = String::new();
                        shown_11.push_str("(");
                        shown_11 += &shown(world, &lateness, ' ', "").await?;
                        shown_11.push_str(" late)");
                        Val::from(shown_11)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.cron:_print_banner`
fn print_banner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        call(world, "builtins:print", Args::default()).await?;
        let rule = op(world, Op::Mul, &text("─"), &Val::Int(73)).await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("┌");
                    shown_3 += &shown(world, &rule, ' ', "").await?;
                    shown_3.push_str("┐");
                    Val::from(shown_3)
                },
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("│"),
                            &op(world, Op::Mul, &text(" "), &Val::Int(25)).await?,
                        )
                        .await?,
                        &world
                            .call(&title, "ljust", Args::new([Val::Int(48)]))
                            .await?,
                    )
                    .await?,
                    &text("│"),
                )
                .await?,
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("└");
                    shown_4 += &shown(world, &rule, ' ', "").await?;
                    shown_4.push_str("┘");
                    Val::from(shown_4)
                },
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        line.clone(),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "CYAN")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_unverified_targets`
fn unverified_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unverified = locals.take("unverified");
        Ok(
            if world
                .is_instance(&unverified, &world.name("builtins:list")?)
                .await?
            {
                world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([world.name("builtins:str")?, unverified.clone()]),
                        )
                        .await?]),
                    )
                    .await?
            } else {
                call(world, "builtins:str", Args::new([unverified.clone()])).await?
            },
        )
    })
}

/// `hermes_cli.cron:cron_list`
fn cron_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let show_all = locals.take("show_all");
        let effective_job_state = world.look_up("cron.jobs:effective_job_state").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.cron:_probe_then_list_jobs",
                Args::default()
                    .with("include_disabled", Val::Bool(true))
                    .with("brief", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let _store_report = part_1;
        let mut jobs = part_2;
        if jobs.is_none() {
            return Ok(Val::None);
        }
        if !world.is_true(&show_all).await? {
            jobs = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &jobs).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let job_2 = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(&job_2, "get", Args::new([text("enabled"), Val::Bool(true)]))
                                .await?,
                        )
                        .await?
                        || (equal(
                            world,
                            &world
                                .call(&effective_job_state, "__call__", Args::new([job_2.clone()]))
                                .await?,
                            &text("paused"),
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_3.push(job_2.clone());
                }
                all_3
            });
        }
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        if !world.is_true(&jobs).await? {
            call(world, "builtins:print", Args::new([call(world, "hermes_cli.cron:color", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("No scheduled jobs in profile '");
shown_6 += &shown(world, &world.call(&get_active_profile_name, "__call__", Args::default()).await?, ' ', "").await?;
shown_6.push_str("'.\nCreate one with 'hermes cron create ...' or the /cron command in chat.");
Val::from(shown_6) }, world.get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM").await?])).await?])).await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.cron:_print_banner",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("Scheduled Jobs (profile: ");
                shown_7 += &shown(
                    world,
                    &world
                        .call(&get_active_profile_name, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(")");
                Val::from(shown_7)
            }]),
        )
        .await?;
        let mut label = Val::None;
        let mut value = Val::None;
        let mut line = Val::None;
        let mut each_8 = Each::of(world, &jobs).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let job = thing_9;
            let badge = {
                let first_10 = world
                    .call(
                        &world.look_up("hermes_cli.cron:_STATE_BADGES").await?,
                        "get",
                        Args::new([world
                            .call(&effective_job_state, "__call__", Args::new([job.clone()]))
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    if world
                        .is_true(
                            &world
                                .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                                .await?,
                        )
                        .await?
                    {
                        Val::tuple([
                            text("[active]"),
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                                .await?,
                        ])
                    } else {
                        Val::tuple([
                            text("[disabled]"),
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ])
                    }
                }
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("  ");
                    shown_11 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                    .await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_11.push_str(" ");
                    shown_11 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::default().all(&badge, world).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
            let mut each_12 = Each::of(
                world,
                &call(world, "hermes_cli.cron:_job_rows", Args::new([job.clone()])).await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                label = part_14;
                value = part_15;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("    ");
                        shown_16 += &shown(
                            world,
                            &op(world, Op::Add, &label, &text(":")).await?,
                            ' ',
                            "<11",
                        )
                        .await?;
                        shown_16 += &shown(world, &value, ' ', "").await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?;
            }
            let mut each_17 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.cron:_job_warnings",
                    Args::new([job.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                line = thing_18;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_19 = String::new();
                        shown_19.push_str("    ");
                        shown_19 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_19)
                    }]),
                )
                .await?;
            }
            call(world, "builtins:print", Args::default()).await?;
        }
        call(
            world,
            "hermes_cli.cron:_warn_if_gateway_not_running",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_last_run_display`
fn last_run_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let last_status = item(world, &job, &text("last_status")).await?;
        if equal(world, &last_status, &text("ok")).await? {
            return call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    text("ok"),
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                        .await?,
                ]),
            )
            .await;
        }
        if equal(world, &last_status, &text("delivery_queued")).await? {
            return call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    text("finished; delivery is still in progress"),
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await;
        }
        if equal(world, &last_status, &text("delivery_failed")).await? {
            return call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("ran, but the result was not delivered (");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_short_reason",
                                Args::new([world
                                    .call(&job, "get", Args::new([text("last_delivery_error")]))
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("). ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_delivery_fix_hint",
                                Args::new([job.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await;
        }
        let mut display = call(
            world,
            "hermes_cli.cron:color",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &last_status, ' ', "").await?;
                    shown_2.push_str(": ");
                    shown_2 += &shown(
                        world,
                        &world
                            .call(&job, "get", Args::new([text("last_error"), text("?")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                },
                world
                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                    .await?,
            ]),
        )
        .await?;
        let streak = call(
            world,
            "builtins:int",
            Args::new([{
                let first_3 = world
                    .call(&job, "get", Args::new([text("failure_streak")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if ordered(world, &streak, &Val::Int(2), std::cmp::Ordering::is_ge).await? {
            display = change(
                world,
                Op::Add,
                &display,
                &call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("  (");
                            shown_4 += &shown(world, &streak, ' ', "").await?;
                            shown_4.push_str(" failures in a row)");
                            Val::from(shown_4)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        Ok(display.clone())
    })
}

/// `hermes_cli.cron:_job_rows`
fn job_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let repeat_info = {
            let first_1 = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let repeat_times = world
            .call(&repeat_info, "get", Args::new([text("times")]))
            .await?;
        let deliver = {
            let first_2 = world
                .call(&job, "get", Args::new([text("deliver")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                list(vec![text("local")])
            }
        };
        let skills = {
            let first_3 = world.call(&job, "get", Args::new([text("skills")])).await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                if world
                    .is_true(&world.call(&job, "get", Args::new([text("skill")])).await?)
                    .await?
                {
                    list(vec![item(world, &job, &text("skill")).await?])
                } else {
                    list(vec![])
                }
            }
        };
        let monitor_source = {
            let first_4 = world
                .call(&job, "get", Args::new([text("monitor_script")]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(&job, "get", Args::new([text("monitor_url")]))
                    .await?
            }
        };
        let mon_state = {
            let first_5 = world
                .call(&job, "get", Args::new([text("monitor_state")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                NewDict::default().done()
            }
        };
        let latest_execution = {
            let first_6 = world
                .call(&job, "get", Args::new([text("latest_execution")]))
                .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                NewDict::default().done()
            }
        };
        let optional = list(vec![
            Val::tuple([
                text("Skills"),
                if world.is_true(&skills).await? {
                    world
                        .call(&text(", "), "join", Args::new([skills.clone()]))
                        .await?
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Script"),
                world.call(&job, "get", Args::new([text("script")])).await?,
            ]),
            Val::tuple([
                text("Monitor"),
                if world.is_true(&monitor_source).await? {
                    {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &monitor_source, ' ', "").await?;
                        shown_7.push_str(" (agent runs only on output change)");
                        Val::from(shown_7)
                    }
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Changed"),
                if world.is_true(&monitor_source).await? {
                    world
                        .call(&mon_state, "get", Args::new([text("last_changed_at")]))
                        .await?
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Mode"),
                if world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("no_agent")]))
                            .await?,
                    )
                    .await?
                {
                    op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                text("no-agent"),
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                                    .await?,
                            ]),
                        )
                        .await?,
                        &text(" (script stdout delivered directly)"),
                    )
                    .await?
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Timezone"),
                world
                    .call(&job, "get", Args::new([text("timezone")]))
                    .await?,
            ]),
            Val::tuple([
                text("Grace"),
                if !world
                    .call(&job, "get", Args::new([text("grace_minutes")]))
                    .await?
                    .is_none()
                {
                    {
                        let mut shown_8 = String::new();
                        shown_8 += &shown(
                            world,
                            &item(world, &job, &text("grace_minutes")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_8.push_str(" min");
                        Val::from(shown_8)
                    }
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Jitter"),
                if world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("jitter_seconds")]))
                            .await?,
                    )
                    .await?
                {
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str("up to ");
                        shown_9 += &shown(
                            world,
                            &item(world, &job, &text("jitter_seconds")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_9.push_str("s");
                        Val::from(shown_9)
                    }
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Workdir"),
                world
                    .call(&job, "get", Args::new([text("workdir")]))
                    .await?,
            ]),
            Val::tuple([
                text("Python"),
                world
                    .call(&job, "get", Args::new([text("interpreter")]))
                    .await?,
            ]),
            Val::tuple([
                text("Last run"),
                if world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("last_status")]))
                            .await?,
                    )
                    .await?
                {
                    {
                        let mut shown_10 = String::new();
                        shown_10 += &shown(
                            world,
                            &world
                                .call(&job, "get", Args::new([text("last_run_at"), text("?")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_10.push_str("  ");
                        shown_10 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_last_run_display",
                                Args::new([job.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    }
                } else {
                    text("")
                },
            ]),
            Val::tuple([
                text("Dispatch"),
                call(
                    world,
                    "hermes_cli.cron:_dispatch_display",
                    Args::new([world
                        .call(&job, "get", Args::new([text("last_dispatch")]))
                        .await?]),
                )
                .await?,
            ]),
            Val::tuple([
                text("Execution"),
                if world.is_true(&latest_execution).await? {
                    {
                        let mut shown_11 = String::new();
                        shown_11 += &shown(
                            world,
                            &world
                                .call(
                                    &latest_execution,
                                    "get",
                                    Args::new([text("status"), text("?")]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str("  ");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(&latest_execution, "get", Args::new([text("id"), text("?")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_11)
                    }
                } else {
                    text("")
                },
            ]),
        ]);
        op(
            world,
            Op::Add,
            &list(vec![
                Val::tuple([
                    text("Name"),
                    world
                        .call(&job, "get", Args::new([text("name"), text("(unnamed)")]))
                        .await?,
                ]),
                Val::tuple([
                    text("Schedule"),
                    world
                        .call(
                            &job,
                            "get",
                            Args::new([
                                text("schedule_display"),
                                world
                                    .call(
                                        &world
                                            .call(
                                                &job,
                                                "get",
                                                Args::new([
                                                    text("schedule"),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                        "get",
                                        Args::new([text("value"), text("?")]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                ]),
                Val::tuple([
                    text("Repeat"),
                    if world.is_true(&repeat_times).await? {
                        {
                            let mut shown_12 = String::new();
                            shown_12 += &shown(
                                world,
                                &world
                                    .call(
                                        &repeat_info,
                                        "get",
                                        Args::new([text("completed"), Val::Int(0)]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_12.push_str("/");
                            shown_12 += &shown(world, &repeat_times, ' ', "").await?;
                            Val::from(shown_12)
                        }
                    } else {
                        text("∞")
                    },
                ]),
                call(
                    world,
                    "hermes_cli.cron:_next_run_row",
                    Args::new([job.clone()]),
                )
                .await?,
                Val::tuple([
                    text("Deliver"),
                    if world
                        .is_instance(&deliver, &world.name("builtins:str")?)
                        .await?
                    {
                        deliver.clone()
                    } else {
                        world
                            .call(&text(", "), "join", Args::new([deliver.clone()]))
                            .await?
                    },
                ]),
            ]),
            &list({
                let mut all_13 = Vec::new();
                let mut each_14 = Each::of(world, &optional).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let [part_16, part_17] = unpack(world, &thing_15).await?;
                    let label = part_16;
                    let value = part_17;
                    if !world.is_true(&value).await? {
                        continue;
                    }
                    all_13.push(Val::tuple([label.clone(), value.clone()]));
                }
                all_13
            }),
        )
        .await
    })
}

/// `hermes_cli.cron:_short_reason`
fn short_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        let first = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = text_.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "splitlines",
                Args::default(),
            )
            .await?;
        let reason = if world.is_true(&first).await? {
            world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &item(world, &first, &Val::Int(0)).await?,
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
        } else {
            text("")
        };
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([reason.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &reason,
                        &slice(
                            world,
                            Val::None,
                            op(world, Op::Sub, &limit, &Val::Int(1)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("…"),
                )
                .await?
            } else {
                {
                    let first_2 = reason.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("no details")
                    }
                }
            },
        )
    })
}

/// `hermes_cli.cron:_delivery_fix_hint`
fn delivery_fix_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str(
                "Check the target with `hermes cron status` or change it with `hermes cron edit ",
            );
            shown_1 += &shown(
                world,
                &world
                    .call(&job, "get", Args::new([text("id"), text("<id>")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" --deliver <target>`.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.cron:_missed_fire_issue`
fn missed_fire_issue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let fire_err = locals.take("fire_err");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("missed scheduled fire at ");
            shown_1 += &shown(
                world,
                &world
                    .call(&fire_err, "get", Args::new([text("at"), text("?")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(": ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.cron:_short_reason",
                    Args::new([item(world, &fire_err, &text("detail")).await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(". The messaging gateway was unreachable. Run `hermes gateway restart`, then `hermes cron run ");
            shown_1 += &shown(
                world,
                &world
                    .call(&job, "get", Args::new([text("id"), text("<id>")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("` to run it now.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.cron:_job_warnings`
fn job_warnings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let lines = list(vec![]);
        let mut queued = Val::None;
        if world
            .is_true(&{
                queued = world
                    .call(&job, "get", Args::new([text("last_delivery_queued")]))
                    .await?;
                queued.clone()
            })
            .await?
        {
            world.call(&lines, "append", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Delivery still in progress (the result was handed off but not confirmed yet): ");
shown_1 += &shown(world, &queued, ' ', "").await?;
Val::from(shown_1) }])).await?;
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("last_delivery_error")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:color",
                                Args::new([
                                    text("⚠ The result was not delivered:"),
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.cron:Colors").await?,
                                            "YELLOW",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(" ");
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_short_reason",
                                Args::new([item(world, &job, &text("last_delivery_error")).await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(". ");
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_delivery_fix_hint",
                                Args::new([job.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
        }
        let mut unverified = Val::None;
        if world
            .is_true(&{
                unverified = world
                    .call(&job, "get", Args::new([text("last_delivery_unverified")]))
                    .await?;
                unverified.clone()
            })
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:color",
                                Args::new([
                                    text("⚠ Delivery UNVERIFIED:"),
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.cron:Colors").await?,
                                            "YELLOW",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" adapter acked ");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_unverified_targets",
                                Args::new([unverified.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" without message_id/raw_response");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        let fire_err = world
            .call(&job, "get", Args::new([text("last_fire_error")]))
            .await?;
        if world
            .is_instance(&fire_err, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&fire_err, "get", Args::new([text("detail")]))
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("⚠ ");
                                shown_4 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.cron:_missed_fire_issue",
                                        Args::new([job.clone(), fire_err.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let last_failure = world
            .call(&job, "get", Args::new([text("last_failure")]))
            .await?;
        if world
            .is_instance(&last_failure, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&last_failure, "get", Args::new([text("detail")]))
                        .await?,
                )
                .await?
        {
            let recovered = Val::Bool(
                contains(
                    world,
                    &set(world, vec![text("ok"), text("delivery_queued")]).await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&job, "get", Args::new([text("last_status")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .await?,
            );
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &{
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("⚠ Last failure at ");
                                    shown_6 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &last_failure,
                                                "get",
                                                Args::new([text("at"), text("?")]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str(": ");
                                    shown_6 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "hermes_cli.cron:_short_reason",
                                            Args::new([item(
                                                world,
                                                &last_failure,
                                                &text("detail"),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_6)
                                },
                                &if world.is_true(&recovered).await? {
                                    text(" — recovered since")
                                } else {
                                    text("")
                                },
                            )
                            .await?,
                            if world.is_true(&recovered).await? {
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                    .await?
                            } else {
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?
                            },
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.cron:cron_tick`
fn cron_tick(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let crontickyielded = world.look_up("cron.scheduler:CronTickYielded").await?;
        let tick = world.look_up("cron.scheduler:tick").await?;
        let begin_process = world
            .look_up("hermes_cli.observability.shared_metrics_process:begin_process")
            .await?;
        world
            .call(&begin_process, "__call__", Args::new([text("cron")]))
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &tick,
                    "__call__",
                    Args::default()
                        .with("verbose", Val::Bool(true))
                        .with("headless", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &crontickyielded).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
call(world, "builtins:print", Args::new([call(world, "hermes_cli.cron:color", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("✗ ");
shown_3 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_3) }, world.get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW").await?])).await?])).await?;
call(world, "builtins:print", Args::new([text("  A fresher gateway process owns the runtime lock and will fire due jobs; this stale process yielded its tick.")])).await?;
return Ok(Flow::Return(Val::Int(1)));
}).await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("✗ Cron tick failed: ");
                                    shown_4 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_4)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "  Check `hermes cron status` and the gateway log for details.",
                        )]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:_delivery_outcome_label`
fn delivery_outcome_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let outcome = locals.take("outcome");
        if !world.is_true(&outcome).await? {
            return Ok(text("-"));
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.cron:_DELIVERY_OUTCOME_LABELS")
                        .await?,
                    "get",
                    Args::new([
                        outcome.clone(),
                        Val::tuple([
                            outcome.clone(),
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                                .await?,
                        ]),
                    ]),
                )
                .await?,
        )
        .await?;
        let label = part_1;
        let label_color = part_2;
        call(
            world,
            "hermes_cli.cron:color",
            Args::new([label.clone(), label_color.clone()]),
        )
        .await
    })
}

/// `hermes_cli.cron:cron_runs`
fn cron_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let limit = locals.take("limit");
        let reported_outcomes = world
            .look_up("cron.delivery_outcome:reported_outcomes")
            .await?;
        let list_executions = world.look_up("cron.executions:list_executions").await?;
        let records = world
            .call(
                &list_executions,
                "__call__",
                Args::default()
                    .with("job_id", job_id.clone())
                    .with("limit", limit.clone()),
            )
            .await?;
        if !world.is_true(&records).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No cron execution attempts recorded.")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let outcomes = world
            .call(&reported_outcomes, "__call__", Args::new([records.clone()]))
            .await?;
        let mut each_1 = Each::of(world, &records).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let record = thing_2;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("id"), text("?")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("  ");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("status"), text("?")]))
                            .await?,
                        ' ',
                        "<9",
                    )
                    .await?;
                    shown_3.push_str("  delivery=");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:_delivery_outcome_label",
                            Args::new([item(
                                world,
                                &outcomes,
                                &item(world, &record, &text("id")).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("  job=");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("job_id"), text("?")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("  source=");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("source"), text("?")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("  ");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("claimed_at"), text("?")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&record, "get", Args::new([text("error")]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("    ");
                        shown_4 +=
                            &shown(world, &item(world, &record, &text("error")).await?, ' ', "")
                                .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:cron_incidents`
fn cron_incidents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let ack_incident = world.look_up("cron.incidents:ack_incident").await?;
        let list_incidents = world.look_up("cron.incidents:list_incidents").await?;
        let action = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("incident_action"), text("list")]),
        )
        .await?;
        if equal(world, &action, &text("ack")).await? {
            let incident_id = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("incident_id"), Val::None]),
            )
            .await?;
            if !world.is_true(&incident_id).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            text("✗ Incident ID required: hermes cron incidents ack <incident_id>"),
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                return Ok(Val::Int(1));
            }
            if world
                .is_true(
                    &world
                        .call(&ack_incident, "__call__", Args::new([incident_id.clone()]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("✓ Incident ");
                                shown_1 += &shown(world, &incident_id, ' ', "").await?;
                                shown_1.push_str(" acknowledged (closed).");
                                Val::from(shown_1)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_2 = String::new();
                                shown_2.push_str("Incident ");
                                shown_2 += &shown(world, &incident_id, ' ', "").await?;
                                shown_2.push_str(" not found or already closed.");
                                Val::from(shown_2)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
            return Ok(Val::Int(0));
        }
        let state = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("state"), Val::None]),
        )
        .await?;
        let incidents = world
            .call(
                &list_incidents,
                "__call__",
                Args::default().with("state", state.clone()),
            )
            .await?;
        if !world.is_true(&incidents).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        text("No cron failure incidents recorded."),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&state).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str("  (filtered by state '");
                                shown_3 += &shown(world, &state, ' ', "").await?;
                                shown_3.push_str("')");
                                Val::from(shown_3)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
            return Ok(Val::Int(0));
        }
        call(
            world,
            "hermes_cli.cron:_print_banner",
            Args::new([text("Cron Failure Incidents")]),
        )
        .await?;
        let mut label = Val::None;
        let mut value = Val::None;
        let mut each_4 = Each::of(world, &incidents).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let inc = thing_5;
            let state_display = call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    item(world, &inc, &text("state")).await?,
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.cron:_INCIDENT_STATE_COLORS")
                                .await?,
                            "get",
                            Args::new([
                                item(world, &inc, &text("state")).await?,
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                                    .await?,
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
            let mut error_text = world
                .call(
                    &call(
                        world,
                        "re:sub",
                        Args::new([text("\\s+"), text(" "), {
                            let first_6 =
                                world.call(&inc, "get", Args::new([text("error")])).await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([error_text.clone()])).await?,
                &Val::Int(160),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                error_text = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &item(
                                world,
                                &error_text,
                                &slice(world, Val::None, Val::Int(157), Val::None).await?,
                            )
                            .await?,
                            "rstrip",
                            Args::default(),
                        )
                        .await?,
                    &text("..."),
                )
                .await?;
            }
            let rows = list(vec![
                Val::tuple([text("Job"), item(world, &inc, &text("job_id")).await?]),
                Val::tuple([
                    text("Type"),
                    world
                        .call(
                            &inc,
                            "get",
                            Args::new([text("failure_type"), text("unknown")]),
                        )
                        .await?,
                ]),
                Val::tuple([
                    text("First seen"),
                    world
                        .call(&inc, "get", Args::new([text("first_seen_at"), text("?")]))
                        .await?,
                ]),
                Val::tuple([
                    text("Last seen"),
                    world
                        .call(&inc, "get", Args::new([text("last_seen_at"), text("?")]))
                        .await?,
                ]),
                Val::tuple([text("Error"), error_text.clone()]),
                Val::tuple([
                    text("Output"),
                    world
                        .call(&inc, "get", Args::new([text("output_file")]))
                        .await?,
                ]),
            ]);
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("  ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                item(world, &inc, &text("id")).await?,
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                    .await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str("  ");
                    shown_7 += &shown(world, &state_display, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
            let mut each_8 = Each::of(world, &rows).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                label = part_10;
                value = part_11;
                if (!equal(world, &label, &text("Output")).await?) || world.is_true(&value).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12.push_str("    ");
                            shown_12 += &shown(
                                world,
                                &op(world, Op::Add, &label, &text(":")).await?,
                                ' ',
                                "<12",
                            )
                            .await?;
                            shown_12 += &shown(world, &value, ' ', "").await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?;
                }
            }
            call(world, "builtins:print", Args::default()).await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_13 = String::new();
                        shown_13.push_str("  ");
                        shown_13 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([incidents.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_13.push_str(
                            " incident(s)  |  ack one with: hermes cron incidents ack <id>",
                        );
                        Val::from(shown_13)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:_ticker_age_is_fresh`
fn ticker_age_is_fresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let age = locals.take("age");
        let ticker_interval_seconds = world.look_up("cron.jobs:TICKER_INTERVAL_SECONDS").await?;
        Ok(Val::Bool(
            !age.is_none()
                && (ordered(
                    world,
                    &age,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Mul, &ticker_interval_seconds, &Val::Int(3)).await?,
                        &Val::Int(20),
                    )
                    .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.cron:_store_unwritable_report`
fn store_unwritable_report(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_cron_store = world.look_up("cron.jobs:_current_cron_store").await?;
        let probe_report = world.look_up("cron.store_health:probe_report").await?;
        world
            .call(
                &probe_report,
                "__call__",
                Args::new([world
                    .get(
                        &world
                            .call(&current_cron_store, "__call__", Args::default())
                            .await?,
                        "cron_dir",
                    )
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.cron:_probe_then_list_jobs`
fn probe_then_list_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_disabled = locals.take("include_disabled");
        let brief = locals.take("brief");
        let list_jobs = world.look_up("cron.jobs:list_jobs").await?;
        let mut report = Val::None;
        if !{
            report = call(
                world,
                "hermes_cli.cron:_store_unwritable_report",
                Args::default(),
            )
            .await?;
            report.clone()
        }
        .is_none()
        {
            call(
                world,
                "hermes_cli.cron:_print_store_unwritable",
                Args::new([report.clone()]).with("brief", brief.clone()),
            )
            .await?;
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                report.clone(),
                world
                    .call(
                        &list_jobs,
                        "__call__",
                        Args::default().with("include_disabled", include_disabled.clone()),
                    )
                    .await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    if report.is_none() {
                        return Err(error_2.clone());
                    }
                    return Ok(Flow::Return(Val::tuple([report.clone(), Val::None])));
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

/// `hermes_cli.cron:_print_store_unwritable`
fn print_store_unwritable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let report = locals.take("report");
        let brief = locals.take("brief");
        if world.is_true(&brief).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("⚠ Cron store ");
                            shown_1 += &shown(
                                world,
                                &item(world, &report, &text("store")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(" is NOT writable (");
                            shown_1 += &shown(
                                world,
                                &item(world, &report, &text("error")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(") — scheduled jobs are being skipped; ");
                            shown_1 +=
                                &shown(world, &item(world, &report, &text("fix")).await?, ' ', "")
                                    .await?;
                            shown_1.push_str(". See `hermes cron status`.");
                            Val::from(shown_1)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    text("⚠ Cron store is NOT writable — scheduled jobs are being skipped"),
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("  ");
                        shown_2 +=
                            &shown(world, &item(world, &report, &text("store")).await?, ' ', "")
                                .await?;
                        shown_2.push_str(": ");
                        shown_2 +=
                            &shown(world, &item(world, &report, &text("error")).await?, ' ', "")
                                .await?;
                        shown_2.push_str(" (last successful write ");
                        shown_2 +=
                            &shown(world, &item(world, &report, &text("since")).await?, ' ', "")
                                .await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("  Fix: ");
                        shown_3 +=
                            &shown(world, &item(world, &report, &text("fix")).await?, ' ', "")
                                .await?;
                        shown_3.push_str(". Each due job then fires once on the next tick.");
                        Val::from(shown_3)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_print_ticker_health`
fn print_ticker_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let restart_command = locals.take("restart_command");
        let get_ticker_heartbeat_age = world.look_up("cron.jobs:get_ticker_heartbeat_age").await?;
        let get_ticker_last_error = world.look_up("cron.jobs:get_ticker_last_error").await?;
        let get_ticker_success_age = world.look_up("cron.jobs:get_ticker_success_age").await?;
        let cron_is_fd_exhaustion_text = world
            .look_up("cron.scheduler:_is_fd_exhaustion_text")
            .await?;
        let stale_code_yield_labels = world
            .look_up("cron.scheduler:stale_code_yield_labels")
            .await?;
        let hb_age = world
            .call(&get_ticker_heartbeat_age, "__call__", Args::default())
            .await?;
        let ok_age = world
            .call(&get_ticker_success_age, "__call__", Args::default())
            .await?;
        let last_error = world
            .call(&get_ticker_last_error, "__call__", Args::default())
            .await?;
        let pid_line = Shared::of(if world.is_true(&pids).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  PID: ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([call(
                                world,
                                "builtins:map",
                                Args::new([world.name("builtins:str")?, pids.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            Val::None
        });
        let warn = world.closure(
            "hermes_cli.cron:_print_ticker_health.<locals>._warn",
            &[],
            print_ticker_health_warn,
            vec![Param {
                name: "headline",
                kind: "",
                default: None,
            }],
            &[("pid_line", &pid_line)],
        );
        if hb_age.is_none() {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([text(
                        "⚠ Gateway is running but the cron ticker has not reported a heartbeat.",
                    )]),
                )
                .await?;
            call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("  Cron jobs will NOT fire until the ticker writes its first heartbeat.\n  If the gateway just started, wait ~60s and re-run `hermes cron status`.\n  If heartbeat never appears, restart: ");
shown_2 += &shown(world, &restart_command, ' ', "").await?;
Val::from(shown_2) }])).await?;
        } else if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.cron:_ticker_age_is_fresh",
                    Args::new([hb_age.clone()]),
                )
                .await?,
            )
            .await?)
        {
            world.call(&warn, "__call__", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("⚠ Gateway is running but the cron ticker looks STALLED — no heartbeat for ");
shown_3 += &shown(world, &call(world, "builtins:int", Args::new([hb_age.clone()])).await?, ' ', "").await?;
shown_3.push_str("s (expected every ~60s).");
Val::from(shown_3) }])).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("  Cron jobs may NOT be firing. Restart: ");
                    shown_4 += &shown(world, &restart_command, ' ', "").await?;
                    Val::from(shown_4)
                }]),
            )
            .await?;
        } else {
            let mut skew = Val::None;
            if !{
                skew = world
                    .call(
                        &stale_code_yield_labels,
                        "__call__",
                        Args::new([last_error.clone()]),
                    )
                    .await?;
                skew.clone()
            }
            .is_none()
            {
                world.call(&warn, "__call__", Args::new([text("⚠ Gateway is running STALE code — its cron ticker yields every tick and fires NOTHING.")])).await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("  Booted on ");
                                shown_5 += &shown(
                                    world,
                                    &item(world, &skew, &Val::Int(0)).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(", checkout is now at ");
                                shown_5 += &shown(
                                    world,
                                    &item(world, &skew, &Val::Int(1)).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5
                                    .push_str(" (the code was updated under the running gateway).");
                                Val::from(shown_5)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("  Restart it onto the new code: ");
                        shown_6 += &shown(world, &restart_command, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            } else if (!ok_age.is_none()
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.cron:_ticker_age_is_fresh",
                            Args::new([ok_age.clone()]),
                        )
                        .await?,
                    )
                    .await?))
                || (ok_age.is_none() && world.is_true(&last_error).await?)
            {
                world
                    .call(
                        &warn,
                        "__call__",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str(
                                "⚠ Gateway and cron ticker are running, but no tick has succeeded ",
                            );
                            shown_7 += &shown(
                                world,
                                &if !ok_age.is_none() {
                                    op(
                                        world,
                                        Op::Add,
                                        &op(
                                            world,
                                            Op::Add,
                                            &text("in "),
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([call(
                                                    world,
                                                    "builtins:int",
                                                    Args::new([ok_age.clone()]),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                        &text("s"),
                                    )
                                    .await?
                                } else {
                                    text("yet")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_7.push_str(" — ticks may be failing.");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                if world.is_true(&last_error).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_8 = String::new();
                                    shown_8.push_str("  Last tick error: ");
                                    shown_8 += &shown(world, &last_error, ' ', "").await?;
                                    Val::from(shown_8)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                    if contains(world, &last_error, &text("Permission denied")).await? {
                        call(
                            world,
                            "builtins:print",
                            Args::new([call(
                                world,
                                "hermes_cli.cron:color",
                                Args::new([
                                    world.look_up("hermes_cli.cron:_PERMISSION_HINT").await?,
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.cron:Colors").await?,
                                            "YELLOW",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    } else if world
                        .is_true(
                            &world
                                .call(
                                    &cron_is_fd_exhaustion_text,
                                    "__call__",
                                    Args::new([last_error.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([call(
                                world,
                                "hermes_cli.cron:color",
                                Args::new([
                                    world.look_up("hermes_cli.cron:_FD_EXHAUSTION_HINT").await?,
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.cron:Colors").await?,
                                            "YELLOW",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    }
                }
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  Check the gateway log for 'Cron tick error'.")]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            text("✓ Gateway is running — cron jobs will fire automatically"),
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                if world.is_true(&pid_line.get()).await? {
                    call(world, "builtins:print", Args::new([pid_line.get()])).await?;
                }
                if !hb_age.is_none() {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("  Ticker heartbeat: ");
                            shown_9 += &shown(
                                world,
                                &call(world, "builtins:int", Args::new([hb_age.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_9.push_str("s ago");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_print_ticker_health.<locals>._warn`
fn print_ticker_health_warn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let headline = locals.take("headline");
        let pid_line = locals.shared("pid_line");
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    headline.clone(),
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&pid_line.get()).await? {
            call(world, "builtins:print", Args::new([pid_line.get()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:cron_status`
fn cron_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let find_gateway_pids = world
            .look_up("hermes_cli.gateway:find_gateway_pids")
            .await?;
        let named_profile_served_by_running_multiplexer = world
            .look_up("hermes_cli.gateway:named_profile_served_by_running_multiplexer")
            .await?;
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        call(world, "builtins:print", Args::default()).await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.cron:_probe_then_list_jobs",
                Args::default().with("include_disabled", Val::Bool(false)),
            )
            .await?,
        )
        .await?;
        let store_report = part_1;
        let active_jobs = part_2;
        if active_jobs.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        text("  Jobs could not be read from the unwritable store."),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        } else if !store_report.is_none() {
            let overdue = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &active_jobs).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let j = thing_5;
                        if !(ordered(
                            world,
                            &{
                                let first_6 = call(
                                    world,
                                    "hermes_cli.cron:_next_run_overdue_seconds",
                                    Args::new([world
                                        .call(&j, "get", Args::new([text("next_run_at")]))
                                        .await?]),
                                )
                                .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::Int(0)
                                }
                            },
                            &Val::Int(0),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_3.push(Val::Int(1));
                    }
                    all_3
                })]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_7 = String::new();
                            shown_7.push_str("  ");
                            shown_7 += &shown(world, &overdue, ' ', "").await?;
                            shown_7.push_str(" due run(s) not fired");
                            Val::from(shown_7)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        if !store_report.is_none() {
            call(world, "builtins:print", Args::default()).await?;
        }
        let provider = call(
            world,
            "hermes_cli.cron:_active_cron_provider_name",
            Args::default(),
        )
        .await?;
        if !equal(world, &provider, &text("builtin")).await? {
            call(world, "builtins:print", Args::new([call(world, "hermes_cli.cron:color", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("✓ Cron provider: ");
shown_8 += &shown(world, &provider, ' ', "").await?;
shown_8.push_str(" — jobs fire via the managed scheduler, not the in-process ticker.");
Val::from(shown_8) }, world.get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN").await?])).await?])).await?;
            call(world, "builtins:print", Args::new([call(world, "hermes_cli.cron:color", Args::new([text("  (No ticker heartbeat is expected for an external provider; due jobs are delivered by an authenticated webhook.)"), world.get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM").await?])).await?])).await?;
        } else {
            let host_gateway_serving = world
                .look_up("gateway.host_topology:host_gateway_serving")
                .await?;
            let active = world
                .call(&get_active_profile_name, "__call__", Args::default())
                .await?;
            let mut host = Val::None;
            let scope_9 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                host = world
                    .call(
                        &host_gateway_serving,
                        "__call__",
                        Args::new([active.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let mut pids = if !host.is_none() {
                list(vec![])
            } else {
                world
                    .call(&find_gateway_pids, "__call__", Args::default())
                    .await?
            };
            let mut gateway_alive_via_lock = Val::Bool(false);
            let mut served_by_multiplexer = Val::Bool(false);
            let mut in_process_ticker = Val::Bool(false);
            let mut get_ticker_heartbeat_age = Val::None;
            if host.is_none() && !world.is_true(&pids).await? {
                let scope_11 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
                    let is_gateway_runtime_lock_active = world
                        .look_up("gateway.status:is_gateway_runtime_lock_active")
                        .await?;
                    gateway_alive_via_lock = world
                        .call(&is_gateway_runtime_lock_active, "__call__", Args::default())
                        .await?;
                    let lock_pid = if world.is_true(&gateway_alive_via_lock).await? {
                        world
                            .call(&get_running_pid, "__call__", Args::default())
                            .await?
                    } else {
                        Val::None
                    };
                    pids = if world.is_true(&lock_pid).await? {
                        list(vec![lock_pid.clone()])
                    } else {
                        pids.clone()
                    };
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                if !world.is_true(&gateway_alive_via_lock).await? {
                    served_by_multiplexer = world
                        .call(
                            &named_profile_served_by_running_multiplexer,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                }
                if !world.is_true(&gateway_alive_via_lock).await?
                    && !world.is_true(&served_by_multiplexer).await?
                {
                    let scope_13 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_13).await?;
                    let done_14 = block(async {
                        get_ticker_heartbeat_age =
                            world.look_up("cron.jobs:get_ticker_heartbeat_age").await?;
                        let ticker_heartbeat_writer_alive = world
                            .look_up("cron.jobs:ticker_heartbeat_writer_alive")
                            .await?;
                        in_process_ticker = {
                            let first_15 = call(
                                world,
                                "hermes_cli.cron:_ticker_age_is_fresh",
                                Args::new([world
                                    .call(&get_ticker_heartbeat_age, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?;
                            if world.is_true(&first_15).await? {
                                world
                                    .call(
                                        &ticker_heartbeat_writer_alive,
                                        "__call__",
                                        Args::default(),
                                    )
                                    .await?
                            } else {
                                first_15
                            }
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_13, done_14).await? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break | Flow::Continue => {}
                    }
                }
            }
            if !host.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("  Scheduler host: ");
                        shown_16 += &shown(
                            world,
                            &world.call(&host, "describe", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?;
                let mut owner = Val::None;
                let scope_17 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_17).await?;
                let done_18 = block(async {
                    let host_multiplexer_serving = world
                        .look_up("hermes_cli.gateway:host_multiplexer_serving")
                        .await?;
                    owner = world
                        .call(
                            &host_multiplexer_serving,
                            "__call__",
                            Args::new([active.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_17, done_18).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                let host_profile = if !owner.is_none() {
                    world.get(&owner, "profile_label").await?
                } else {
                    text("default")
                };
                call(
                    world,
                    "hermes_cli.cron:_print_ticker_health",
                    Args::new([list(vec![world.get(&host, "pid").await?])]).with(
                        "restart_command",
                        {
                            let mut shown_19 = String::new();
                            shown_19.push_str("hermes --profile ");
                            shown_19 += &shown(world, &host_profile, ' ', "").await?;
                            shown_19.push_str(" gateway restart");
                            Val::from(shown_19)
                        },
                    ),
                )
                .await?;
            } else if world.is_true(&pids).await?
                || world.is_true(&gateway_alive_via_lock).await?
                || world.is_true(&served_by_multiplexer).await?
                || world.is_true(&in_process_ticker).await?
            {
                if world.is_true(&served_by_multiplexer).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "  Scheduler host: the host gateway (multiplexing this profile)",
                        )]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.cron:_print_ticker_health",
                        Args::new([list(vec![])]).with(
                            "restart_command",
                            text("hermes --profile default gateway restart"),
                        ),
                    )
                    .await?;
                } else if world.is_true(&in_process_ticker).await? {
                    call(world, "builtins:print", Args::new([{ let mut shown_20 = String::new();
shown_20.push_str("  Scheduler host: an in-process ticker (hermes serve / Desktop backend) ticking profile '");
shown_20 += &shown(world, &active, ' ', "").await?;
shown_20.push_str("'");
Val::from(shown_20) }])).await?;
                    call(
                        world,
                        "hermes_cli.cron:_print_ticker_health",
                        Args::new([list(vec![])]).with(
                            "restart_command",
                            text("restart the Hermes Desktop app (or its serve backend)"),
                        ),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "hermes_cli.cron:_print_ticker_health",
                        Args::new([pids.clone()]),
                    )
                    .await?;
                }
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_21 = String::new();
                                shown_21.push_str("✗ No scheduler is serving profile '");
                                shown_21 += &shown(world, &active, ' ', "").await?;
                                shown_21.push_str("' — its cron jobs will NOT fire");
                                Val::from(shown_21)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                let scope_22 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_22).await?;
                let done_23 = block(async {
                    let ticker_interval_seconds =
                        world.look_up("cron.jobs:TICKER_INTERVAL_SECONDS").await?;
                    get_ticker_heartbeat_age =
                        world.look_up("cron.jobs:get_ticker_heartbeat_age").await?;
                    let hb_age = world
                        .call(&get_ticker_heartbeat_age, "__call__", Args::default())
                        .await?;
                    if !hb_age.is_none()
                        && (ordered(
                            world,
                            &hb_age,
                            &op(
                                world,
                                Op::Add,
                                &op(world, Op::Mul, &ticker_interval_seconds, &Val::Int(3)).await?,
                                &Val::Int(20),
                            )
                            .await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([call(
                                world,
                                "hermes_cli.cron:color",
                                Args::new([
                                    {
                                        let mut shown_24 = String::new();
                                        shown_24.push_str("  Scheduler last ticked ");
                                        shown_24 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "hermes_cli.cron:_format_lateness",
                                                Args::new([hb_age.clone()]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_24.push_str(
                                            " ago — jobs that came due since then have not fired.",
                                        );
                                        Val::from(shown_24)
                                    },
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.cron:Colors").await?,
                                            "YELLOW",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_22, done_23).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                call(world, "builtins:print", Args::new([text("\n  Start the ONE host gateway (it multiplexes every profile, this one included):\n    hermes --profile default gateway install   # user service\n    sudo hermes --profile default gateway install --system  # Linux servers: boot-time service\n    hermes --profile default gateway run       # Or run in foreground")])).await?;
                if !contains(
                    world,
                    &Val::tuple([text("default"), text("custom")]),
                    &active,
                )
                .await?
                {
                    call(world, "builtins:print", Args::new([text("\n  It serves this profile automatically. If a per-profile service or gateway\n  from an older release is still installed, fold it in (preflight + dry run):\n      hermes --profile default gateway migrate --multiplex --dry-run\n      hermes --profile default gateway migrate --multiplex\n  Check: hermes cron status from this profile should show its ticker heartbeat.\n")])).await?;
                }
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "hermes_cli.cron:_print_active_jobs_summary",
            Args::new([active_jobs.clone()]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_print_active_jobs_summary`
fn print_active_jobs_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        if !world.is_true(&jobs).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("  No active jobs")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let timedelta = world.look_up("datetime:timedelta").await?;
        let spread_offset_seconds = world
            .look_up("cron.occurrences:spread_offset_seconds")
            .await?;
        let mut parsed = Val::None;
        let next_runs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &jobs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let j_2 = thing_3;
                if !(!{
                    parsed = world
                        .call(
                            &parse_aware,
                            "__call__",
                            Args::new([world
                                .call(&j_2, "get", Args::new([text("next_run_at")]))
                                .await?]),
                        )
                        .await?;
                    parsed.clone()
                }
                .is_none())
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &parsed,
                                "astimezone",
                                Args::new([world.look_up("hermes_cli.cron:UTC").await?]),
                            )
                            .await?,
                        &world
                            .call(
                                &timedelta,
                                "__call__",
                                Args::default().with(
                                    "seconds",
                                    world
                                        .call(
                                            &spread_offset_seconds,
                                            "__call__",
                                            Args::new([
                                                j_2.clone(),
                                                item(world, &j_2, &text("next_run_at")).await?,
                                            ]),
                                        )
                                        .await?,
                                ),
                            )
                            .await?,
                    )
                    .await?,
                    item(world, &j_2, &text("next_run_at")).await?,
                    j_2.clone(),
                ]));
            }
            all_1
        });
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("  ");
                shown_4 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([jobs.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" active job(s)");
                Val::from(shown_4)
            }]),
        )
        .await?;
        if world.is_true(&next_runs).await? {
            let [part_5, part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "builtins:min",
                    Args::new([next_runs.clone()]).with(
                        "key",
                        world.closure(
                            "hermes_cli.cron:_print_active_jobs_summary.<locals>.<lambda>",
                            &[],
                            print_active_jobs_summary_lambda,
                            vec![Param {
                                name: "run",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            let _unused = part_5;
            let earliest = part_6;
            let earliest_job = part_7;
            let overdue_by = call(
                world,
                "hermes_cli.cron:_effective_overdue_seconds",
                Args::new([earliest_job.clone(), earliest.clone()]),
            )
            .await?;
            if !overdue_by.is_none()
                && (ordered(
                    world,
                    &overdue_by,
                    &world
                        .look_up("hermes_cli.cron:_OVERDUE_GRACE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_8 = String::new();
                                shown_8.push_str("  ⚠ Next run ");
                                shown_8 += &shown(world, &earliest, ' ', "").await?;
                                shown_8.push_str(" is OVERDUE — passed ");
                                shown_8 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.cron:_format_lateness",
                                        Args::new([overdue_by.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(
                                    " ago but the job has not fired (is the scheduler running?)",
                                );
                                Val::from(shown_8)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("  Next run: ");
                        shown_9 += &shown(world, &earliest, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            }
        }
        let late = list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &jobs).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let j_2 = thing_12;
                if !(world
                    .is_instance(
                        &world
                            .call(&j_2, "get", Args::new([text("last_dispatch")]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                    && (contains(
                        world,
                        &Val::tuple([text("late"), text("catch_up")]),
                        &world
                            .call(
                                &item(world, &j_2, &text("last_dispatch")).await?,
                                "get",
                                Args::new([text("kind")]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_10.push(j_2.clone());
            }
            all_10
        });
        if world.is_true(&late).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_13 = String::new();
                            shown_13.push_str("  ⚠ ");
                            shown_13 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([late.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_13.push_str(" job(s) last fired late:");
                            Val::from(shown_13)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            let mut each_14 = Each::of(world, &late).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let j = thing_15;
                let d = item(world, &j, &text("last_dispatch")).await?;
                let late_by = call(
                    world,
                    "hermes_cli.cron:_format_lateness",
                    Args::new([world
                        .call(
                            &d,
                            "get",
                            Args::new([text("lateness_seconds"), Val::Int(0)]),
                        )
                        .await?]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_16 = String::new();
                            shown_16.push_str("    ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&j, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str("  ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&j, "get", Args::new([text("name"), text("(unnamed)")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str(": ");
                            shown_16 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cron:_dispatch_kind_label",
                                    Args::new([world
                                        .call(&d, "get", Args::new([text("kind")]))
                                        .await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str(", scheduled ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&d, "get", Args::new([text("scheduled_at"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str(", ran ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&d, "get", Args::new([text("dispatched_at"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str(" ");
                            Val::from(shown_16)
                        },
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_17 = String::new();
                                    shown_17.push_str("(");
                                    shown_17 += &shown(world, &late_by, ' ', "").await?;
                                    shown_17.push_str(" late)");
                                    Val::from(shown_17)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_print_active_jobs_summary.<locals>.<lambda>`
fn print_active_jobs_summary_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run = locals.take("run");
        Ok(item(world, &run, &Val::Int(0)).await?)
    })
}

/// `hermes_cli.cron:_scripts_dir_for_cron`
fn scripts_dir_for_cron(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = world.look_up("cron.jobs:CRON_DIR").await?;
        op(
            world,
            Op::Div,
            &world.get(&cron_dir, "parent").await?,
            &text("scripts"),
        )
        .await
    })
}

/// `hermes_cli.cron:_script_health_issue`
fn script_health_issue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script = locals.take("script");
        let scripts_dir = world
            .call(
                &call(
                    world,
                    "hermes_cli.cron:_scripts_dir_for_cron",
                    Args::default(),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let raw = world
            .call(
                &call(world, "hermes_cli.cron:Path", Args::new([script.clone()])).await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        let path = if world
            .is_true(&world.call(&raw, "is_absolute", Args::default()).await?)
            .await?
        {
            world.call(&raw, "resolve", Args::default()).await?
        } else {
            world
                .call(
                    &op(world, Op::Div, &scripts_dir, &raw).await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        };
        let mut done_1 = block(async {
            world
                .call(&path, "relative_to", Args::new([scripts_dir.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_3 = String::new();
                        shown_3.push_str("script resolves outside ");
                        shown_3 += &shown(world, &scripts_dir, ' ', "").await?;
                        shown_3.push_str(": ");
                        shown_3 += &shown(world, &script, 'r', "").await?;
                        Val::from(shown_3)
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("script not found: ");
                shown_4 += &shown(world, &path, ' ', "").await?;
                Val::from(shown_4)
            });
        }
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("script path is not a file: ");
                shown_5 += &shown(world, &path, ' ', "").await?;
                Val::from(shown_5)
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:_next_run_overdue_issue`
fn next_run_overdue_issue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let next_run = locals.take("next_run");
        let job = locals.take("job");
        let overdue_s = call(
            world,
            "hermes_cli.cron:_effective_overdue_seconds",
            Args::new([job.clone(), next_run.clone()]),
        )
        .await?;
        if overdue_s.is_none() {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("next_run_at is not a valid timestamp: ");
                shown_1 += &shown(world, &next_run, 'r', "").await?;
                Val::from(shown_1)
            });
        }
        if ordered(
            world,
            &overdue_s,
            &world
                .look_up("hermes_cli.cron:_OVERDUE_GRACE_SECONDS")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let amount = if ordered(
            world,
            &overdue_s,
            &Val::Int(3600),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            {
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &op(world, Op::Div, &overdue_s, &Val::Int(3600)).await?,
                    ' ',
                    ".1f",
                )
                .await?;
                shown_2.push_str("h");
                Val::from(shown_2)
            }
        } else {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(
                    world,
                    &op(world, Op::Div, &overdue_s, &Val::Int(60)).await?,
                    ' ',
                    ".0f",
                )
                .await?;
                shown_3.push_str("m");
                Val::from(shown_3)
            }
        };
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("next_run_at is ");
            shown_4 += &shown(world, &amount, ' ', "").await?;
            shown_4.push_str(" overdue — job is not firing (is the scheduler running?)");
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.cron:_cron_doctor_issues_for_job`
fn cron_doctor_issues_for_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let issues = list(vec![]);
        let last_status = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&job, "get", Args::new([text("last_status")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&last_status).await?
            && (!contains(
                world,
                &set(
                    world,
                    vec![text("ok"), text("delivery_failed"), text("delivery_queued")],
                )
                .await?,
                &last_status,
            )
            .await?)
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("last run failed: ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_3 = world
                                                .call(&job, "get", Args::new([text("last_error")]))
                                                .await?;
                                            if world.is_true(&first_3).await? {
                                                first_3
                                            } else {
                                                text("unknown error")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
        }
        let mut delivery_err = Val::None;
        if world
            .is_true(&{
                delivery_err = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&job, "get", Args::new([text("last_delivery_error")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                delivery_err.clone()
            })
            .await?
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("last run finished but the result was not delivered (");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_short_reason",
                                Args::new([delivery_err.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("). ");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cron:_delivery_fix_hint",
                                Args::new([job.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
        }
        let mut unverified = Val::None;
        if world
            .is_true(&{
                unverified = world
                    .call(&job, "get", Args::new([text("last_delivery_unverified")]))
                    .await?;
                unverified.clone()
            })
            .await?
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &text("last delivery unverified (adapter acked without evidence): "),
                        &call(
                            world,
                            "hermes_cli.cron:_unverified_targets",
                            Args::new([unverified.clone()]),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
        }
        let mut dispatch = Val::None;
        if world
            .is_instance(
                &{
                    dispatch = world
                        .call(&job, "get", Args::new([text("last_dispatch")]))
                        .await?;
                    dispatch.clone()
                },
                &world.name("builtins:dict")?,
            )
            .await?
        {
            let mut label = Val::None;
            if world
                .is_true(&{
                    label = call(
                        world,
                        "hermes_cli.cron:_dispatch_kind_label",
                        Args::new([world
                            .call(&dispatch, "get", Args::new([text("kind")]))
                            .await?]),
                    )
                    .await?;
                    label.clone()
                })
                .await?
            {
                world
                    .call(
                        &issues,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("last fire was ");
                            shown_6 += &shown(world, &label, ' ', "").await?;
                            shown_6.push_str(" (scheduled ");
                            shown_6 += &shown(
                                world,
                                &world
                                    .call(
                                        &dispatch,
                                        "get",
                                        Args::new([text("scheduled_at"), text("?")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str(", ");
                            shown_6 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cron:_format_lateness",
                                    Args::new([world
                                        .call(
                                            &dispatch,
                                            "get",
                                            Args::new([text("lateness_seconds"), Val::Int(0)]),
                                        )
                                        .await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6
                                .push_str(" late). This warning clears at the next on-time fire.");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
        }
        let mut fire_err = Val::None;
        if world
            .is_instance(
                &{
                    fire_err = world
                        .call(&job, "get", Args::new([text("last_fire_error")]))
                        .await?;
                    fire_err.clone()
                },
                &world.name("builtins:dict")?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&fire_err, "get", Args::new([text("detail")]))
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:_missed_fire_issue",
                        Args::new([job.clone(), fire_err.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                    .await?,
            )
            .await?
            && (!contains(
                world,
                &set(world, vec![text("paused"), text("completed")]).await?,
                &world.call(&job, "get", Args::new([text("state")])).await?,
            )
            .await?)
        {
            let next_run = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_7 = world
                                .call(&job, "get", Args::new([text("next_run_at")]))
                                .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let issue = if world.is_true(&next_run).await? {
                call(
                    world,
                    "hermes_cli.cron:_next_run_overdue_issue",
                    Args::new([next_run.clone()]).with("job", job.clone()),
                )
                .await?
            } else {
                text("active job has no next_run_at")
            };
            if world.is_true(&issue).await? {
                world
                    .call(&issues, "append", Args::new([issue.clone()]))
                    .await?;
            }
        }
        let script = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_8 = world.call(&job, "get", Args::new([text("script")])).await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("no_agent")]))
                    .await?,
            )
            .await?
            && !world.is_true(&script).await?
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([text("no-agent job has no script")]),
                )
                .await?;
        }
        let mut script_issue = Val::None;
        if world.is_true(&script).await?
            && world
                .is_true(&{
                    script_issue = call(
                        world,
                        "hermes_cli.cron:_script_health_issue",
                        Args::new([script.clone()]),
                    )
                    .await?;
                    script_issue.clone()
                })
                .await?
        {
            world
                .call(&issues, "append", Args::new([script_issue.clone()]))
                .await?;
        }
        let workdir = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_9 = world
                            .call(&job, "get", Args::new([text("workdir")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&workdir).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.cron:Path",
                                        Args::new([workdir.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &issues,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("workdir not found: ");
                        shown_10 += &shown(world, &workdir, ' ', "").await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("timezone")]))
                    .await?,
            )
            .await?
        {
            let zone_for_job = world.look_up("cron.jobs_time:zone_for_job").await?;
            if world
                .call(&zone_for_job, "__call__", Args::new([job.clone()]))
                .await?
                .is_none()
            {
                world.call(&issues, "append", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("timezone ");
shown_11 += &shown(world, &item(world, &job, &text("timezone")).await?, 'r', "").await?;
shown_11.push_str(" is not a valid IANA zone; the job falls back to the profile timezone");
Val::from(shown_11) }])).await?;
            }
        }
        if !world
            .call(&job, "get", Args::new([text("grace_minutes")]))
            .await?
            .is_none()
        {
            let normalize_grace_minutes = world
                .look_up("cron.jobs_time:normalize_grace_minutes")
                .await?;
            let mut done_12 = block(async {
                world
                    .call(
                        &normalize_grace_minutes,
                        "__call__",
                        Args::new([world
                            .call(&job, "get", Args::new([text("grace_minutes")]))
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                    let exc = Val::from(error_13.clone());
                    done_12 = block(async {
                        world
                            .call(
                                &issues,
                                "append",
                                Args::new([{
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("grace_minutes is unusable (");
                                    shown_14 += &shown(world, &exc, ' ', "").await?;
                                    shown_14.push_str(")");
                                    Val::from(shown_14)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_12, Ok(Flow::Next)) {
                done_12 = block(async {
                    if !equal(
                        world,
                        &world
                            .call(
                                &{
                                    let first_15 = world
                                        .call(&job, "get", Args::new([text("schedule")]))
                                        .await?;
                                    if world.is_true(&first_15).await? {
                                        first_15
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("kind")]),
                            )
                            .await?,
                        &text("cron"),
                    )
                    .await?
                    {
                        world
                            .call(
                                &issues,
                                "append",
                                Args::new([text(
                                    "grace_minutes has no effect on a non-cron schedule",
                                )]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(issues.clone())
    })
}

/// `hermes_cli.cron:cron_doctor`
fn cron_doctor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let list_jobs = world.look_up("cron.jobs:list_jobs").await?;
        let jobs = world
            .call(
                &list_jobs,
                "__call__",
                Args::default().with("include_disabled", Val::Bool(false)),
            )
            .await?;
        let mut issues = Val::None;
        let findings = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &jobs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job_2 = thing_3;
                if !(world
                    .is_true(&{
                        issues = call(
                            world,
                            "hermes_cli.cron:_cron_doctor_issues_for_job",
                            Args::new([job_2.clone()]),
                        )
                        .await?;
                        issues.clone()
                    })
                    .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([job_2.clone(), issues.clone()]));
            }
            all_1
        });
        if !world.is_true(&findings).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        text("✓ Cron doctor found no issues"),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            let note = if world.is_true(&jobs).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("  Checked ");
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([jobs.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" active job(s).");
                    Val::from(shown_4)
                }
            } else {
                text("  No active jobs configured.")
            };
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        note.clone(),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let issue_count = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &findings).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let _unused = part_8;
                    let issues_2 = part_9;
                    all_5.push(call(world, "builtins:len", Args::new([issues_2.clone()])).await?);
                }
                all_5
            })]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("Cron doctor found ");
                        shown_10 += &shown(world, &issue_count, ' ', "").await?;
                        shown_10.push_str(" issue(s) across ");
                        shown_10 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([findings.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_10.push_str(" job(s):");
                        Val::from(shown_10)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let mut issue = Val::None;
        let mut each_11 = Each::of(world, &findings).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let job = part_13;
            issues = part_14;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("  ");
                    shown_15 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                                    .await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_15.push_str(" ");
                    shown_15 += &shown(
                        world,
                        &world
                            .call(&job, "get", Args::new([text("name"), text("(unnamed)")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
            let mut each_16 = Each::of(world, &issues).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                issue = thing_17;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_18 = String::new();
                        shown_18.push_str("    - ");
                        shown_18 += &shown(world, &issue, ' ', "").await?;
                        Val::from(shown_18)
                    }]),
                )
                .await?;
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    text("Review the findings above, then run `hermes cron doctor` again."),
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::Int(1))
    })
}

/// `hermes_cli.cron:_job_api_kwargs`
fn job_api_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.look_up("hermes_cli.cron:_JOB_ARG_FIELDS").await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let api_key = part_4;
                let attr = part_5;
                new_1.put(
                    api_key.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), attr.clone(), Val::None]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.cron:_print_job_details`
fn print_job_details(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_data = locals.take("job_data");
        let mut each_1 = Each::of(
            world,
            &world.look_up("hermes_cli.cron:_JOB_DETAIL_LINES").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let template = part_4;
            if world
                .is_true(
                    &world
                        .call(&job_data, "get", Args::new([key.clone()]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([world
                        .call(
                            &template,
                            "format",
                            Args::new([item(world, &job_data, &key).await?]),
                        )
                        .await?]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:cron_create`
fn cron_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let result = call(
            world,
            "hermes_cli.cron:_cron_api",
            Args::default()
                .with("action", text("create"))
                .with("schedule", world.get(&args_, "schedule").await?)
                .with("prompt", world.get(&args_, "prompt").await?)
                .with(
                    "skill",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("skill"), Val::None]),
                    )
                    .await?,
                )
                .with(
                    "skills",
                    call(
                        world,
                        "hermes_cli.cron:_normalize_skills",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("skill"), Val::None]),
                            )
                            .await?,
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("skills"), Val::None]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .with("no_agent", {
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("no_agent"), Val::Bool(false)]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                })
                .all_named(
                    &if world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("paused"), Val::Bool(false)]),
                            )
                            .await?,
                        )
                        .await?
                        || (!call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("paused_reason"), Val::None]),
                        )
                        .await?
                        .is_none())
                    {
                        {
                            let new_2 = NewDict::default();
                            new_2.put(text("paused"), world.get(&args_, "paused").await?);
                            new_2.put(
                                text("paused_reason"),
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.clone(), text("paused_reason"), Val::None]),
                                )
                                .await?,
                            );
                            new_2.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?
                .all_named(
                    &call(
                        world,
                        "hermes_cli.cron:_job_api_kwargs",
                        Args::new([args_.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("Failed to create job: ");
                            shown_3 += &shown(
                                world,
                                &world
                                    .call(
                                        &result,
                                        "get",
                                        Args::new([text("error"), text("unknown error")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_3)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("Created job: ");
                        shown_4 += &shown(
                            world,
                            &item(world, &result, &text("job_id")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("  Name: ");
                shown_5 +=
                    &shown(world, &item(world, &result, &text("name")).await?, ' ', "").await?;
                shown_5.push_str("\n  Schedule: ");
                shown_5 += &shown(
                    world,
                    &item(world, &result, &text("schedule")).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            }]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("skills")]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("  Skills: ");
                    shown_6 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([item(world, &result, &text("skills")).await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.cron:_print_job_details",
            Args::new([world
                .call(
                    &result,
                    "get",
                    Args::new([text("job"), NewDict::default().done()]),
                )
                .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &result,
                                "get",
                                Args::new([text("job"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("enabled"), Val::Bool(true)]),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Created PAUSED — resume to schedule, or explicitly run now.",
                )]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("  Next run: ");
                    shown_7 += &shown(
                        world,
                        &item(world, &result, &text("next_run_at")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.cron:_warn_if_gateway_not_running",
            Args::default(),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:cron_edit`
fn cron_edit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let ambiguousjobreference = world.look_up("cron.jobs:AmbiguousJobReference").await?;
        let resolve_job_ref = world.look_up("cron.jobs:resolve_job_ref").await?;
        let mut job = Val::None;
        let mut done_1 = block(async {
            job = world
                .call(
                    &resolve_job_ref,
                    "__call__",
                    Args::new([world.get(&args_, "job_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &ambiguousjobreference).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                    let mut each_3 = Each::of(world, &world.get(&exc, "matches").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let m = thing_4;
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("  ");
                                shown_5 +=
                                    &shown(world, &item(world, &m, &text("id")).await?, ' ', "")
                                        .await?;
                                shown_5.push_str("  (name: ");
                                shown_5 += &shown(
                                    world,
                                    &world.call(&m, "get", Args::new([text("name")])).await?,
                                    'r',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(")");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                    }
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&job).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("Job not found: ");
                            shown_6 +=
                                &shown(world, &world.get(&args_, "job_id").await?, ' ', "").await?;
                            Val::from(shown_6)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let existing_skills = call(
            world,
            "builtins:list",
            Args::new([{
                let first_7 = world.call(&job, "get", Args::new([text("skills")])).await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    if world
                        .is_true(&world.call(&job, "get", Args::new([text("skill")])).await?)
                        .await?
                    {
                        list(vec![item(world, &job, &text("skill")).await?])
                    } else {
                        list(vec![])
                    }
                }
            }]),
        )
        .await?;
        let replacement_skills = call(
            world,
            "hermes_cli.cron:_normalize_skills",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("skill"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("skills"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let add_skills = {
            let first_8 = call(
                world,
                "hermes_cli.cron:_normalize_skills",
                Args::new([
                    Val::None,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("add_skills"), Val::None]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                list(vec![])
            }
        };
        let remove_skills = call(
            world,
            "builtins:set",
            Args::new([{
                let first_9 = call(
                    world,
                    "hermes_cli.cron:_normalize_skills",
                    Args::new([
                        Val::None,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("remove_skills"), Val::None]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let mut final_skills = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("clear_skills"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            final_skills = list(vec![]);
        } else if !replacement_skills.is_none() {
            final_skills = replacement_skills.clone();
        } else if world.is_true(&add_skills).await? || world.is_true(&remove_skills).await? {
            final_skills = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &existing_skills).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let skill = thing_12;
                    if !(!contains(world, &remove_skills, &skill).await?) {
                        continue;
                    }
                    all_10.push(skill.clone());
                }
                all_10
            });
            final_skills = change(
                world,
                Op::Add,
                &final_skills,
                &list({
                    let mut all_13 = Vec::new();
                    let mut each_14 = Each::of(world, &add_skills).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let skill = thing_15;
                        if !(!contains(world, &final_skills, &skill).await?) {
                            continue;
                        }
                        all_13.push(skill.clone());
                    }
                    all_13
                }),
            )
            .await?;
        }
        let result = call(
            world,
            "hermes_cli.cron:_cron_api",
            Args::default()
                .with("action", text("update"))
                .with("job_id", world.get(&args_, "job_id").await?)
                .with(
                    "schedule",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("schedule"), Val::None]),
                    )
                    .await?,
                )
                .with(
                    "prompt",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("prompt"), Val::None]),
                    )
                    .await?,
                )
                .with("skills", final_skills.clone())
                .with(
                    "no_agent",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("no_agent"), Val::None]),
                    )
                    .await?,
                )
                .all_named(
                    &call(
                        world,
                        "hermes_cli.cron:_job_api_kwargs",
                        Args::new([args_.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_16 = String::new();
                            shown_16.push_str("Failed to update job: ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(
                                        &result,
                                        "get",
                                        Args::new([text("error"), text("unknown error")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_16)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let updated = item(world, &result, &text("job")).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_17 = String::new();
                        shown_17.push_str("Updated job: ");
                        shown_17 += &shown(
                            world,
                            &item(world, &updated, &text("job_id")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_17)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_18 = String::new();
                shown_18.push_str("  Name: ");
                shown_18 +=
                    &shown(world, &item(world, &updated, &text("name")).await?, ' ', "").await?;
                shown_18.push_str("\n  Schedule: ");
                shown_18 += &shown(
                    world,
                    &item(world, &updated, &text("schedule")).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_18)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([
                if world
                    .is_true(
                        &world
                            .call(&updated, "get", Args::new([text("skills")]))
                            .await?,
                    )
                    .await?
                {
                    {
                        let mut shown_19 = String::new();
                        shown_19.push_str("  Skills: ");
                        shown_19 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([item(world, &updated, &text("skills")).await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_19)
                    }
                } else {
                    text("  Skills: none")
                },
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.cron:_print_job_details",
            Args::new([updated.clone()]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:_job_action`
fn job_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let job_id = locals.take("job_id");
        let success_verb = locals.take("success_verb");
        let mut stateless_token = Val::None;
        let mut session_async_delivery = Val::None;
        if equal(world, &action, &text("run")).await? {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                session_async_delivery = world
                    .look_up("gateway.session_context:_SESSION_ASYNC_DELIVERY")
                    .await?;
                stateless_token = world
                    .call(
                        &session_async_delivery,
                        "set",
                        Args::new([Val::Bool(false)]),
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
        }
        let mut result = Val::None;
        let done_3 = block(async {
            result = call(
                world,
                "hermes_cli.cron:_cron_api",
                Args::default()
                    .with("action", action.clone())
                    .with("job_id", job_id.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_4 = block(async {
            if !stateless_token.is_none() {
                world
                    .call(
                        &session_async_delivery,
                        "reset",
                        Args::new([stateless_token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("Failed to ");
                            shown_5 += &shown(world, &action, ' ', "").await?;
                            shown_5.push_str(" job: ");
                            shown_5 += &shown(
                                world,
                                &world
                                    .call(
                                        &result,
                                        "get",
                                        Args::new([text("error"), text("unknown error")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let job = {
            let first_7 = world.call(&result, "get", Args::new([text("job")])).await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = world
                        .call(&result, "get", Args::new([text("removed_job")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        NewDict::default().done()
                    }
                }
            }
        };
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_8 = String::new();
                        shown_8 += &shown(world, &success_verb, ' ', "").await?;
                        shown_8.push_str(" job: ");
                        shown_8 += &shown(
                            world,
                            &world
                                .call(&job, "get", Args::new([text("name"), job_id.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_8.push_str(" (");
                        shown_8 += &shown(world, &job_id, ' ', "").await?;
                        shown_8.push_str(")");
                        Val::from(shown_8)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        if (contains(
            world,
            &set(world, vec![text("resume"), text("run")]).await?,
            &action,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &result,
                                    "get",
                                    Args::new([text("job"), NewDict::default().done()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("next_run_at")]),
                        )
                        .await?,
                )
                .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("  Next run: ");
                    shown_9 += &shown(
                        world,
                        &item(
                            world,
                            &item(world, &result, &text("job")).await?,
                            &text("next_run_at"),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
        }
        if equal(world, &action, &text("run")).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("  ");
                    shown_10 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cron:_run_outcome",
                            Args::new([world
                                .call(
                                    &result,
                                    "get",
                                    Args::new([text("job"), NewDict::default().done()]),
                                )
                                .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("executed")]))
                        .await?,
                )
                .await?
                && matches!(
                    world
                        .call(&job, "get", Args::new([text("execution_success")]))
                        .await?,
                    Val::Bool(false)
                )
                && (!equal(
                    world,
                    &world
                        .call(&job, "get", Args::new([text("last_status")]))
                        .await?,
                    &text("cancelled"),
                )
                .await?)
                && !(world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("delegation_id")]))
                            .await?,
                    )
                    .await?)
                && (!equal(
                    world,
                    &world
                        .call(&job, "get", Args::new([text("execution_mode")]))
                        .await?,
                    &text("background"),
                )
                .await?)
            {
                return Ok(Val::Int(1));
            }
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:_run_outcome`
fn run_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("delegation_id")]))
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Running in background (delegation ");
                shown_1 += &shown(
                    world,
                    &item(world, &job, &text("delegation_id")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(").");
                Val::from(shown_1)
            });
        }
        if equal(
            world,
            &world
                .call(&job, "get", Args::new([text("execution_mode")]))
                .await?,
            &text("background"),
        )
        .await?
        {
            return Ok(text("Running in background."));
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("executed")]))
                    .await?,
            )
            .await?
        {
            if !(world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("execution_success")]))
                        .await?,
                )
                .await?)
                && (equal(
                    world,
                    &world
                        .call(&job, "get", Args::new([text("last_status")]))
                        .await?,
                    &text("cancelled"),
                )
                .await?)
            {
                return Ok(text("Ran now: cancelled."));
            }
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Ran now: ");
                shown_2 += &shown(
                    world,
                    &if world
                        .is_true(
                            &world
                                .call(&job, "get", Args::new([text("execution_success")]))
                                .await?,
                        )
                        .await?
                    {
                        text("succeeded")
                    } else {
                        text("failed")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(".");
                Val::from(shown_2)
            });
        }
        Ok({
            let first_3 = world
                .call(&job, "get", Args::new([text("execution_skipped")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                text("It will run on the next scheduler tick.")
            }
        })
    })
}

/// `hermes_cli.cron:cron_resume`
fn cron_resume(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let run_at = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("run_at"), Val::None]),
        )
        .await?;
        let run_now = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("run_now"), Val::Bool(false)]),
        )
        .await?;
        if world.is_true(&run_at).await? && world.is_true(&run_now).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        text("Use exactly one of --at or --run-now."),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        if !world.is_true(&run_at).await? && !world.is_true(&run_now).await? {
            return call(
                world,
                "hermes_cli.cron:_job_action",
                Args::new([
                    text("resume"),
                    world.get(&args_, "job_id").await?,
                    text("Resumed"),
                ]),
            )
            .await;
        }
        let ambiguousjobreference = world.look_up("cron.jobs:AmbiguousJobReference").await?;
        let hermes_now = world.look_up("cron.jobs:_hermes_now").await?;
        let rearm_oneshot = world.look_up("cron.jobs:rearm_oneshot").await?;
        let mut job = Val::None;
        let mut done_1 = block(async {
            job = world
                .call(
                    &rearm_oneshot,
                    "__call__",
                    Args::new([
                        world.get(&args_, "job_id").await?,
                        if world.is_true(&run_now).await? {
                            world
                                .call(
                                    &world.call(&hermes_now, "__call__", Args::default()).await?,
                                    "isoformat",
                                    Args::default(),
                                )
                                .await?
                        } else {
                            run_at.clone()
                        },
                    ]),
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
                    ambiguousjobreference.clone(),
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("Failed to re-arm job: ");
                                    shown_3 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&job).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("Job not found: ");
                            shown_4 +=
                                &shown(world, &world.get(&args_, "job_id").await?, ' ', "").await?;
                            Val::from(shown_4)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        call(
            world,
            "builtins:print",
            Args::new([op(
                world,
                Op::Add,
                &call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("Re-armed job: ");
                            shown_5 += &shown(
                                world,
                                &world
                                    .call(
                                        &job,
                                        "get",
                                        Args::new([
                                            text("name"),
                                            world.get(&args_, "job_id").await?,
                                        ]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(" (");
                            shown_5 +=
                                &shown(world, &world.get(&args_, "job_id").await?, ' ', "").await?;
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                            .await?,
                    ]),
                )
                .await?,
                &{
                    let mut shown_6 = String::new();
                    shown_6.push_str("\n  Next run: ");
                    shown_6 += &shown(
                        world,
                        &world
                            .call(&job, "get", Args::new([text("next_run_at")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                },
            )
            .await?]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:cron_notepad`
fn cron_notepad(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let notepad = world.look_up("cron.notepad").await?;
        let job_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("job_id"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let action = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("notepad_action"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("list")
            }
        };
        let key = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("key"), Val::None]),
        )
        .await?;
        let value = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("value"), Val::None]),
        )
        .await?;
        if !world.is_true(&job_id).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        text("A job ID is required."),
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let mut done_3 = block(async {
            if !contains(
                world,
                &Val::tuple([text("set"), text("get"), text("delete")]),
                &action,
            )
            .await?
            {
                let notes = world
                    .call(&notepad, "list_notes", Args::new([job_id.clone()]))
                    .await?;
                if !world.is_true(&notes).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("Notepad for job ");
                                    shown_4 += &shown(world, &job_id, ' ', "").await?;
                                    shown_4.push_str(" is empty.");
                                    Val::from(shown_4)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "DIM")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                }
                let mut each_5 = Each::of(world, &notes).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let note = thing_6;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("  ");
                            shown_7 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cron:color",
                                    Args::new([
                                        item(world, &note, &text("key")).await?,
                                        world
                                            .get(
                                                &world.look_up("hermes_cli.cron:Colors").await?,
                                                "YELLOW",
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_7.push_str(" = ");
                            shown_7 +=
                                &shown(world, &item(world, &note, &text("value")).await?, ' ', "")
                                    .await?;
                            shown_7.push_str("\n    ");
                            shown_7 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cron:color",
                                    Args::new([
                                        op(
                                            world,
                                            Op::Add,
                                            &text("updated: "),
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([item(
                                                    world,
                                                    &note,
                                                    &text("updated_at"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                        world
                                            .get(
                                                &world.look_up("hermes_cli.cron:Colors").await?,
                                                "DIM",
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                }
                return Ok(Flow::Return(Val::Int(0)));
            }
            let usage_args = if equal(world, &action, &text("set")).await? {
                text("set <key> <value>")
            } else {
                {
                    let mut shown_8 = String::new();
                    shown_8 += &shown(world, &action, ' ', "").await?;
                    shown_8.push_str(" <key>");
                    Val::from(shown_8)
                }
            };
            if key.is_none() || ((equal(world, &action, &text("set")).await?) && value.is_none()) {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_9 = String::new();
                                shown_9.push_str("Usage: hermes cron notepad <job_id> ");
                                shown_9 += &shown(world, &usage_args, ' ', "").await?;
                                Val::from(shown_9)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                return Ok(Flow::Return(Val::Int(1)));
            }
            if equal(world, &action, &text("set")).await? {
                world
                    .call(
                        &notepad,
                        "set_note",
                        Args::new([job_id.clone(), key.clone(), value.clone()]),
                    )
                    .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("Set notepad key '");
                                shown_10 += &shown(world, &key, ' ', "").await?;
                                shown_10.push_str("' for job ");
                                shown_10 += &shown(world, &job_id, ' ', "").await?;
                                shown_10.push_str(".");
                                Val::from(shown_10)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            if equal(world, &action, &text("get")).await? {
                let stored = world
                    .call(
                        &notepad,
                        "get_note",
                        Args::new([job_id.clone(), key.clone()]),
                    )
                    .await?;
                if !stored.is_none() {
                    call(world, "builtins:print", Args::new([stored.clone()])).await?;
                    return Ok(Flow::Return(Val::Int(0)));
                }
            } else if world
                .is_true(
                    &world
                        .call(
                            &notepad,
                            "delete_note",
                            Args::new([job_id.clone(), key.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cron:color",
                        Args::new([
                            {
                                let mut shown_11 = String::new();
                                shown_11.push_str("Deleted notepad key '");
                                shown_11 += &shown(world, &key, ' ', "").await?;
                                shown_11.push_str("' for job ");
                                shown_11 += &shown(world, &job_id, ' ', "").await?;
                                shown_11.push_str(".");
                                Val::from(shown_11)
                            },
                            world
                                .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_12 = String::new();
                            shown_12.push_str("No notepad key '");
                            shown_12 += &shown(world, &key, ' ', "").await?;
                            shown_12.push_str("' for job ");
                            shown_12 += &shown(world, &job_id, ' ', "").await?;
                            shown_12.push_str(".");
                            Val::from(shown_12)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Flow::Return(Val::Int(1)));
        })
        .await;
        if let Err(error_13) = &done_3 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_13.clone());
                done_3 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.cron:color",
                            Args::new([
                                {
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("Notepad error: ");
                                    shown_14 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_14)
                                },
                                world
                                    .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cron:cron_cancel`
fn cron_cancel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let result = call(
            world,
            "hermes_cli.cron:_cron_api",
            Args::default()
                .with("action", text("cancel"))
                .with("job_id", world.get(&args_, "job_id").await?)
                .with(
                    "reason",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("reason"), Val::None]),
                    )
                    .await?,
                ),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("Failed to cancel run: ");
                            shown_1 += &shown(
                                world,
                                &world
                                    .call(
                                        &result,
                                        "get",
                                        Args::new([text("error"), text("unknown error")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_1)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "RED")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let job = {
            let first_2 = world.call(&result, "get", Args::new([text("job")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        let label = {
            let mut shown_3 = String::new();
            shown_3 += &shown(
                world,
                &world
                    .call(
                        &job,
                        "get",
                        Args::new([text("name"), world.get(&args_, "job_id").await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(" (");
            shown_3 += &shown(world, &world.get(&args_, "job_id").await?, ' ', "").await?;
            shown_3.push_str(")");
            Val::from(shown_3)
        };
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("cancelled")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.cron:color",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("Nothing to cancel for ");
                            shown_4 += &shown(world, &label, ' ', "").await?;
                            Val::from(shown_4)
                        },
                        world
                            .get(&world.look_up("hermes_cli.cron:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.cron:color",
                Args::new([
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("Cancel requested for ");
                        shown_5 += &shown(world, &label, ' ', "").await?;
                        Val::from(shown_5)
                    },
                    world
                        .get(&world.look_up("hermes_cli.cron:Colors").await?, "GREEN")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  Execution: ");
                shown_6 += &shown(
                    world,
                    &item(world, &result, &text("execution_id")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" (pid ");
                shown_6 += &shown(
                    world,
                    &world.call(&result, "get", Args::new([text("pid")])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(")");
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("  ");
                shown_7 += &shown(
                    world,
                    &world
                        .call(&result, "get", Args::new([text("detail"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.cron:<lambda>:1070`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.cron:cron_list",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([a.clone(), text("all"), Val::Bool(false)]),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `hermes_cli.cron:<lambda>:1071`
fn lambda_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "hermes_cli.cron:cron_status", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `hermes_cli.cron:<lambda>:1072`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "hermes_cli.cron:cron_doctor", Args::default()).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1073`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "hermes_cli.cron:cron_tick", Args::default()).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1074`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.cron:cron_runs",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([a.clone(), text("job_id"), Val::None]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([a.clone(), text("limit"), Val::Int(20)]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `hermes_cli.cron:<lambda>:1075`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "hermes_cli.cron:cron_incidents",
            Args::new([a.clone()]),
        )
        .await?)
    })
}

/// `hermes_cli.cron:<lambda>:1076`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "hermes_cli.cron:cron_notepad",
            Args::new([a.clone()]),
        )
        .await?)
    })
}

/// `hermes_cli.cron:<lambda>:1077`
fn lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(world, "hermes_cli.cron:cron_create", Args::new([a.clone()])).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1078`
fn lambda_9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(world, "hermes_cli.cron:cron_edit", Args::new([a.clone()])).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1079`
fn lambda_10(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "hermes_cli.cron:_job_action",
            Args::new([
                text("pause"),
                world.get(&a, "job_id").await?,
                text("Paused"),
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.cron:<lambda>:1080`
fn lambda_11(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(world, "hermes_cli.cron:cron_resume", Args::new([a.clone()])).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1081`
fn lambda_12(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "hermes_cli.cron:_job_action",
            Args::new([
                text("run"),
                world.get(&a, "job_id").await?,
                text("Triggered"),
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.cron:<lambda>:1082`
fn lambda_13(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(world, "hermes_cli.cron:cron_cancel", Args::new([a.clone()])).await?)
    })
}

/// `hermes_cli.cron:<lambda>:1083`
fn lambda_14(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "hermes_cli.cron:_job_action",
            Args::new([
                text("remove"),
                world.get(&a, "job_id").await?,
                text("Removed"),
            ]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cron:_normalize_skills", normalize_skills),
    code!("hermes_cli.cron:_cron_api", cron_api),
    code!(
        "hermes_cli.cron:_active_cron_provider_name",
        active_cron_provider_name
    ),
    code!(
        "hermes_cli.cron:_builtin_gateway_liveness",
        builtin_gateway_liveness
    ),
    code!(
        "hermes_cli.cron:_warn_if_gateway_not_running",
        warn_if_gateway_not_running
    ),
    code!("hermes_cli.cron:_format_lateness", format_lateness),
    code!("hermes_cli.cron:_dispatch_kind_label", dispatch_kind_label),
    code!(
        "hermes_cli.cron:_next_run_overdue_seconds",
        next_run_overdue_seconds
    ),
    code!(
        "hermes_cli.cron:_effective_overdue_seconds",
        effective_overdue_seconds
    ),
    code!("hermes_cli.cron:_next_run_row", next_run_row),
    code!("hermes_cli.cron:_dispatch_display", dispatch_display),
    code!("hermes_cli.cron:_print_banner", print_banner),
    code!("hermes_cli.cron:_unverified_targets", unverified_targets),
    code!("hermes_cli.cron:cron_list", cron_list),
    code!("hermes_cli.cron:_last_run_display", last_run_display),
    code!("hermes_cli.cron:_job_rows", job_rows),
    code!("hermes_cli.cron:_short_reason", short_reason),
    code!("hermes_cli.cron:_delivery_fix_hint", delivery_fix_hint),
    code!("hermes_cli.cron:_missed_fire_issue", missed_fire_issue),
    code!("hermes_cli.cron:_job_warnings", job_warnings),
    code!("hermes_cli.cron:cron_tick", cron_tick),
    code!(
        "hermes_cli.cron:_delivery_outcome_label",
        delivery_outcome_label
    ),
    code!("hermes_cli.cron:cron_runs", cron_runs),
    code!("hermes_cli.cron:cron_incidents", cron_incidents),
    code!("hermes_cli.cron:_ticker_age_is_fresh", ticker_age_is_fresh),
    code!(
        "hermes_cli.cron:_store_unwritable_report",
        store_unwritable_report
    ),
    code!(
        "hermes_cli.cron:_probe_then_list_jobs",
        probe_then_list_jobs
    ),
    code!(
        "hermes_cli.cron:_print_store_unwritable",
        print_store_unwritable
    ),
    code!("hermes_cli.cron:_print_ticker_health", print_ticker_health),
    code!("hermes_cli.cron:cron_status", cron_status),
    code!(
        "hermes_cli.cron:_print_active_jobs_summary",
        print_active_jobs_summary
    ),
    code!(
        "hermes_cli.cron:_scripts_dir_for_cron",
        scripts_dir_for_cron
    ),
    code!("hermes_cli.cron:_script_health_issue", script_health_issue),
    code!(
        "hermes_cli.cron:_next_run_overdue_issue",
        next_run_overdue_issue
    ),
    code!(
        "hermes_cli.cron:_cron_doctor_issues_for_job",
        cron_doctor_issues_for_job
    ),
    code!("hermes_cli.cron:cron_doctor", cron_doctor),
    code!("hermes_cli.cron:_job_api_kwargs", job_api_kwargs),
    code!("hermes_cli.cron:_print_job_details", print_job_details),
    code!("hermes_cli.cron:cron_create", cron_create),
    code!("hermes_cli.cron:cron_edit", cron_edit),
    code!("hermes_cli.cron:_job_action", job_action),
    code!("hermes_cli.cron:_run_outcome", run_outcome),
    code!("hermes_cli.cron:cron_resume", cron_resume),
    code!("hermes_cli.cron:cron_notepad", cron_notepad),
    code!("hermes_cli.cron:cron_cancel", cron_cancel),
    code!("hermes_cli.cron:<lambda>:1070", lambda),
    code!("hermes_cli.cron:<lambda>:1071", lambda_2),
    code!("hermes_cli.cron:<lambda>:1072", lambda_3),
    code!("hermes_cli.cron:<lambda>:1073", lambda_4),
    code!("hermes_cli.cron:<lambda>:1074", lambda_5),
    code!("hermes_cli.cron:<lambda>:1075", lambda_6),
    code!("hermes_cli.cron:<lambda>:1076", lambda_7),
    code!("hermes_cli.cron:<lambda>:1077", lambda_8),
    code!("hermes_cli.cron:<lambda>:1078", lambda_9),
    code!("hermes_cli.cron:<lambda>:1079", lambda_10),
    code!("hermes_cli.cron:<lambda>:1080", lambda_11),
    code!("hermes_cli.cron:<lambda>:1081", lambda_12),
    code!("hermes_cli.cron:<lambda>:1082", lambda_13),
    code!("hermes_cli.cron:<lambda>:1083", lambda_14),
];
