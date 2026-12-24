//! `cron.scheduler_tick` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_tick:_log_tick_yield_once`
fn log_tick_yield_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let now = call(world, "time:monotonic", Args::default()).await?;
        let last_reason = world
            .call(
                &world.look_up("cron.scheduler_tick:_last_yield_log").await?,
                "get",
                Args::new([text("reason")]),
            )
            .await?;
        let last_at = world
            .call(
                &world.look_up("cron.scheduler_tick:_last_yield_log").await?,
                "get",
                Args::new([text("at"), Val::Float(0.0)]),
            )
            .await?;
        if (!equal(world, &last_reason, &reason).await?)
            || (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &call(world, "builtins:float", Args::new([last_at.clone()])).await?,
                )
                .await?,
                &world
                    .look_up("cron.scheduler_tick:_YIELD_LOG_INTERVAL_SECONDS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            world.call(&world.look_up("cron.scheduler_tick:logger").await?, "error", Args::new([text("Cron tick yielded: this process is running stale code (%s) and a fresher gateway owns the runtime lock — jobs will fire from that process. Restart this one to reclaim its ticks."), reason.clone()])).await?;
        }
        put_global(world, "cron.scheduler_tick", "_last_yield_log", {
            let new_1 = NewDict::default();
            new_1.put(text("reason"), reason.clone());
            new_1.put(text("at"), now.clone());
            new_1.done()
        })
        .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_tick:tick`
fn tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verbose = locals.take("verbose");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let sync = locals.take("sync");
        let can_dispatch = locals.take("can_dispatch");
        let headless = locals.take("headless");
        let retirement = world
            .look_up("hermes_cli.backend_retirement:retirement")
            .await?;
        let run_elsewhere_for_home = world
            .look_up("hermes_cli.profiles_run_elsewhere:run_elsewhere_for_home")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        if !world
            .call(
                &run_elsewhere_for_home,
                "__call__",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?
            .is_none()
        {
            return Ok(Val::Int(0));
        }
        let scope_1 = world.call(&retirement, "work", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let admitted = entered_3;
            if !world.is_true(&admitted).await? {
                return Ok(Flow::Return(Val::Int(0)));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "cron.scheduler_tick:_tick_admitted",
                    Args::new([
                        verbose.clone(),
                        adapters.clone(),
                        loop_.clone(),
                        sync.clone(),
                    ])
                    .with("can_dispatch", can_dispatch.clone())
                    .with("headless", headless.clone()),
                )
                .await?,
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

/// `cron.scheduler_tick:_acquire_tick_lock_or_degrade`
fn acquire_tick_lock_or_degrade(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sched = locals.take("_sched");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&sched, "_get_lock_paths", Args::default())
                .await?,
        )
        .await?;
        let lock_dir = part_1;
        let lock_file = part_2;
        world
            .call(&sched, "_ensure_cron_dir", Args::new([lock_dir.clone()]))
            .await?;
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&sched, "_acquire_tick_lock", Args::new([lock_file.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    if !contains(
                        world,
                        &world
                            .get(
                                &world.look_up("cron.scheduler_tick:store_health").await?,
                                "UNWRITABLE_ERRNOS",
                            )
                            .await?,
                        &world.get(&exc, "errno").await?,
                    )
                    .await?
                    {
                        return Err(error_4.clone());
                    }
                    world
                        .call(
                            &world.look_up("cron.scheduler_tick:store_health").await?,
                            "note_unwritable",
                            Args::new([exc.clone(), text("tick lock unavailable"), text("lock")])
                                .with("cron_dir", lock_dir.clone()),
                        )
                        .await?;
                    world
                        .call(&sched, "_sweep_mcp_orphans", Args::default())
                        .await?;
                    return Ok(Flow::Return(Val::None));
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

/// `cron.scheduler_tick:_advance_or_drop_recurring`
fn advance_or_drop_recurring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sched = locals.take("_sched");
        let due_jobs = locals.take("due_jobs");
        let mut done_1 = block(async {
            world
                .call(
                    &sched,
                    "advance_next_runs",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &due_jobs).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let job = thing_4;
                            all_2.push(item(world, &job, &text("id")).await?);
                        }
                        all_2
                    })]),
                )
                .await?;
            return Ok(Flow::Return(due_jobs.clone()));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    let skipped = list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &due_jobs).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let j = thing_8;
                            if !(world
                                .is_true(
                                    &call(
                                        world,
                                        "cron.scheduler_tick:is_recurring",
                                        Args::new([j.clone()]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_6.push(j.clone());
                        }
                        all_6
                    });
                    world
                        .call(
                            &world.look_up("cron.scheduler_tick:store_health").await?,
                            "note_unwritable",
                            Args::new([
                                exc.clone(),
                                {
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("skipped ");
                                    shown_9 += &shown(
                                        world,
                                        &call(world, "builtins:len", Args::new([skipped.clone()]))
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_9.push_str(" recurring job(s)");
                                    Val::from(shown_9)
                                },
                                text("advance"),
                                skipped.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(world, &due_jobs).await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let j = thing_12;
                            if !(!(world
                                .is_true(
                                    &call(
                                        world,
                                        "cron.scheduler_tick:is_recurring",
                                        Args::new([j.clone()]),
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_10.push(j.clone());
                        }
                        all_10
                    })));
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

/// `cron.scheduler_tick:_tick_admitted`
fn tick_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verbose = locals.shared("verbose");
        let adapters = locals.shared("adapters");
        let loop_ = locals.shared("loop");
        let sync = locals.take("sync");
        let can_dispatch = locals.take("can_dispatch");
        let headless = locals.take("headless");
        let sched = Shared::of(world.look_up("cron.scheduler").await?);
        let skew = world
            .call(
                &sched.get(),
                "_should_yield_tick_to_fresh_gateway",
                Args::default(),
            )
            .await?;
        if !skew.is_none() {
            call(
                world,
                "cron.scheduler_tick:_log_tick_yield_once",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("boot=");
                    shown_1 +=
                        &shown(world, &item(world, &skew, &Val::Int(0)).await?, ' ', "").await?;
                    shown_1.push_str(" disk=");
                    shown_1 +=
                        &shown(world, &item(world, &skew, &Val::Int(1)).await?, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Err(raised(
                world,
                &world
                    .call(
                        &sched.get(),
                        "CronTickYielded",
                        Args::new([
                            item(world, &skew, &Val::Int(0)).await?,
                            item(world, &skew, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?,
            )
            .await);
        }
        let lock_fd = call(
            world,
            "cron.scheduler_tick:_acquire_tick_lock_or_degrade",
            Args::new([sched.get()]),
        )
        .await?;
        if lock_fd.is_none() {
            return Ok(Val::Int(0));
        }
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:ImportError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let estop_check_paused = world.look_up("agent.estop:check_paused").await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &estop_check_paused,
                                "__call__",
                                Args::new([text("cron"), world.get(&sched.get(), "logger").await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Int(0)));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !can_dispatch.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&can_dispatch, "__call__", Args::default())
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &world.get(&sched.get(), "logger").await?,
                        "debug",
                        Args::new([text(
                            "Cron dispatch paused while gateway drains existing work",
                        )]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            call(
                world,
                "cron.scheduler_tick:_pre_dispatch_housekeeping",
                Args::new([sched.get(), headless.clone()]),
            )
            .await?;
            let mut done_5 = block(async {
                world
                    .call(
                        &sched.get(),
                        "_maybe_run_worktree_maintenance",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let wt_exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.get(&sched.get(), "logger").await?,
                                "debug",
                                Args::new([
                                    text("Worktree maintenance dispatch failed: %s"),
                                    wt_exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let mut due_jobs = world
                .call(&sched.get(), "get_due_jobs", Args::default())
                .await?;
            world
                .call(
                    &sched.get(),
                    "_sweep_stale_inflight_for_tick",
                    Args::new([due_jobs.clone()]),
                )
                .await?;
            if world.is_true(&headless).await? {
                let refuse_agent_jobs_without_gateway = world
                    .look_up("cron.scheduler_gateway_gate:refuse_agent_jobs_without_gateway")
                    .await?;
                due_jobs = world
                    .call(
                        &refuse_agent_jobs_without_gateway,
                        "__call__",
                        Args::new([due_jobs.clone()]),
                    )
                    .await?;
            }
            if !world.is_true(&due_jobs).await? {
                if world.is_true(&verbose.get()).await? {
                    world
                        .call(
                            &world.get(&sched.get(), "logger").await?,
                            "info",
                            Args::new([
                                text("%s - No jobs due"),
                                world
                                    .call(
                                        &world
                                            .call(&sched.get(), "_hermes_now", Args::default())
                                            .await?,
                                        "strftime",
                                        Args::new([text("%H:%M:%S")]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.look_up("cron.scheduler_tick:store_health").await?,
                        "recheck_idle",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(&sched.get(), "_sweep_mcp_orphans", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world.look_up("cron.scheduler_tick:store_health").await?,
                            "dispatch_blocked",
                            Args::new([due_jobs.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(&sched.get(), "_sweep_mcp_orphans", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            if world.is_true(&verbose.get()).await? {
                world
                    .call(
                        &world.get(&sched.get(), "logger").await?,
                        "info",
                        Args::new([
                            text("%s - %s job(s) due"),
                            world
                                .call(
                                    &world
                                        .call(&sched.get(), "_hermes_now", Args::default())
                                        .await?,
                                    "strftime",
                                    Args::new([text("%H:%M:%S")]),
                                )
                                .await?,
                            call(world, "builtins:len", Args::new([due_jobs.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
            due_jobs = call(
                world,
                "cron.scheduler_tick:_advance_or_drop_recurring",
                Args::new([sched.get(), due_jobs.clone()]),
            )
            .await?;
            if !world.is_true(&due_jobs).await? {
                world
                    .call(&sched.get(), "_sweep_mcp_orphans", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::Int(0)));
            }
            let max_workers = world
                .call(
                    &sched.get(),
                    "_resolve_max_parallel_workers",
                    Args::default(),
                )
                .await?;
            if world.is_true(&verbose.get()).await? {
                world
                    .call(
                        &world.get(&sched.get(), "logger").await?,
                        "info",
                        Args::new([
                            text("Running %d job(s) in parallel (max_workers=%s)"),
                            call(world, "builtins:len", Args::new([due_jobs.clone()])).await?,
                            if world.is_true(&max_workers).await? {
                                max_workers.clone()
                            } else {
                                text("unbounded")
                            },
                        ]),
                    )
                    .await?;
            }
            let process_job = world.closure(
                "cron.scheduler_tick:_tick_admitted.<locals>._process_job",
                &[],
                tick_admitted_process_job,
                vec![Param {
                    name: "job",
                    kind: "",
                    default: None,
                }],
                &[
                    ("_sched", &sched),
                    ("adapters", &adapters),
                    ("loop", &loop_),
                    ("verbose", &verbose),
                ],
            );
            let results = list(vec![]);
            let all_futures = list(vec![]);
            let pool = world
                .call(
                    &sched.get(),
                    "_get_parallel_pool",
                    Args::new([max_workers.clone()]),
                )
                .await?;
            let mut each_7 = Each::of(world, &due_jobs).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let job = thing_8;
                let fut = world
                    .call(
                        &sched.get(),
                        "_submit_with_guard",
                        Args::new([job.clone(), pool.clone(), process_job.clone()]),
                    )
                    .await?;
                if fut.is_none() {
                    continue;
                }
                world
                    .call(&all_futures, "append", Args::new([fut.clone()]))
                    .await?;
                if !world.is_true(&sync).await? {
                    world
                        .call(&results, "append", Args::new([Val::Bool(true)]))
                        .await?;
                }
            }
            if world.is_true(&sync).await? {
                let mut exc = Val::None;
                let mut each_9 = Each::of(
                    world,
                    &call(
                        world,
                        "concurrent.futures:as_completed",
                        Args::new([all_futures.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let f = thing_10;
                    let mut done_11 = block(async {
                        world
                            .call(
                                &results,
                                "append",
                                Args::new([world.call(&f, "result", Args::default()).await?]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_12) = &done_11 {
                        let error_12 = error_12.clone();
                        if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                            exc = Val::from(error_12.clone());
                            done_11 = block(async {
                                world
                                    .call(
                                        &world.get(&sched.get(), "logger").await?,
                                        "error",
                                        Args::new([
                                            text("Cron job future failed: %s"),
                                            exc.clone(),
                                        ]),
                                    )
                                    .await?;
                                world
                                    .call(&results, "append", Args::new([Val::Bool(false)]))
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_11? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                world
                    .call(&sched.get(), "_sweep_mcp_orphans", Args::default())
                    .await?;
                return Ok(Flow::Return(
                    call(world, "builtins:sum", Args::new([results.clone()])).await?,
                ));
            }
            world
                .call(
                    &sched.get(),
                    "_sweep_mcp_orphans_when_all_done",
                    Args::new([all_futures.clone()]),
                )
                .await?;
            return Ok(Flow::Return(
                call(world, "builtins:sum", Args::new([results.clone()])).await?,
            ));
        })
        .await;
        let end_13 = block(async {
            world
                .call(
                    &sched.get(),
                    "_release_tick_lock",
                    Args::new([lock_fd.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_13 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_tick:_tick_admitted.<locals>._process_job`
fn tick_admitted_process_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let sched = locals.shared("_sched");
        let adapters = locals.shared("adapters");
        let loop_ = locals.shared("loop");
        let verbose = locals.shared("verbose");
        world
            .call(
                &sched.get(),
                "_process_due_job",
                Args::new([job.clone(), adapters.get(), loop_.get(), verbose.get()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_tick:_log_tick_yield_once",
        log_tick_yield_once
    ),
    code!("cron.scheduler_tick:tick", tick),
    code!(
        "cron.scheduler_tick:_acquire_tick_lock_or_degrade",
        acquire_tick_lock_or_degrade
    ),
    code!(
        "cron.scheduler_tick:_advance_or_drop_recurring",
        advance_or_drop_recurring
    ),
    code!("cron.scheduler_tick:_tick_admitted", tick_admitted),
];
