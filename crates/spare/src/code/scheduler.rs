//! `cron.scheduler` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler:_failure_streak_nudge`
fn failure_streak_nudge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let schedule_kind = world
            .call(
                &{
                    let first_1 = world
                        .call(&job, "get", Args::new([text("schedule")]))
                        .await?;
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
        if !contains(
            world,
            &set(world, vec![text("cron"), text("interval")]).await?,
            &schedule_kind,
        )
        .await?
        {
            return Ok(text(""));
        }
        let mut threshold = Val::None;
        let mut done_2 = block(async {
            let cfg = {
                let first_3 = call(world, "cron.scheduler:load_config", Args::default()).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    NewDict::default().done()
                }
            };
            threshold = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(
                        &if world
                            .is_instance(&cfg, &world.name("builtins:dict")?)
                            .await?
                        {
                            {
                                let first_4 =
                                    world.call(&cfg, "get", Args::new([text("cron")])).await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    NewDict::default().done()
                                }
                            }
                        } else {
                            NewDict::default().done()
                        },
                        "get",
                        Args::new([text("failure_nudge_threshold"), Val::Int(3)]),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    threshold = Val::Int(3);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &threshold, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(text(""));
        }
        let streak = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([{
                    let first_6 = world
                        .call(&job, "get", Args::new([text("failure_streak")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        if ordered(world, &streak, &threshold, std::cmp::Ordering::is_lt).await? {
            return Ok(text(""));
        }
        let job_ref = {
            let first_8 = world.call(&job, "get", Args::new([text("name")])).await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                {
                    let first_7 = world.call(&job, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        text("this job")
                    }
                }
            }
        };
        Ok({
            let mut shown_9 = String::new();
            shown_9.push_str("\nThis job has failed ");
            shown_9 += &shown(world, &streak, ' ', "").await?;
            shown_9.push_str(" runs in a row — worth a review. Fix its prompt/config, or pause it with `hermes cron pause ");
            shown_9 += &shown(world, &job_ref, ' ', "").await?;
            shown_9.push_str("` (resume/remove also available) to stop the noise.");
            Val::from(shown_9)
        })
    })
}

/// `cron.scheduler:_summarize_cron_failure_for_delivery`
fn summarize_cron_failure_for_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let error = locals.take("error");
        let classify_cron_failure_reason = world
            .look_up("cron.scheduler_failure_copy:classify_cron_failure_reason")
            .await?;
        let generic_failure_notice = world
            .look_up("cron.scheduler_failure_copy:generic_failure_notice")
            .await?;
        let inactivity_notice = world
            .look_up("cron.scheduler_failure_copy:inactivity_notice")
            .await?;
        let provider_failure_notice = world
            .look_up("cron.scheduler_failure_copy:provider_failure_notice")
            .await?;
        let source_failure_notice = world
            .look_up("cron.scheduler_failure_copy:source_failure_notice")
            .await?;
        let job_name = {
            let first_2 = world.call(&job, "get", Args::new([text("name")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world.call(&job, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("cron job")
                    }
                }
            }
        };
        let job_id = {
            let first_3 = world.call(&job, "get", Args::new([text("id")])).await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                job_name.clone()
            }
        };
        let text_ = world
            .call(
                &{
                    let first_4 = error.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("unknown error")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let lower = world.call(&text_, "lower", Args::default()).await?;
        let mut notice = Val::None;
        if !{
            notice = world
                .call(
                    &source_failure_notice,
                    "__call__",
                    Args::new([job_name.clone(), job_id.clone(), text_.clone()]),
                )
                .await?;
            notice.clone()
        }
        .is_none()
        {
            return Ok(notice.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "re:search",
                    Args::new([text("idle for \\d+s\\s*\\(limit \\d+s\\)"), lower.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world
                .call(
                    &inactivity_notice,
                    "__call__",
                    Args::new([job_name.clone(), job_id.clone()]),
                )
                .await;
        }
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("no_agent")]))
                    .await?,
            )
            .await?)
        {
            notice = world
                .call(
                    &provider_failure_notice,
                    "__call__",
                    Args::new([
                        job_name.clone(),
                        job_id.clone(),
                        world
                            .call(
                                &classify_cron_failure_reason,
                                "__call__",
                                Args::new([text_.clone()]),
                            )
                            .await?,
                    ])
                    .with(
                        "backup_provider_phrase",
                        call(
                            world,
                            "cron.scheduler:_fallback_chain_phrase",
                            Args::new([job.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "provider",
                        world
                            .call(&job, "get", Args::new([text("provider")]))
                            .await?,
                    ),
                )
                .await?;
            if !notice.is_none() {
                return Ok(notice.clone());
            }
        }
        let mut cleaned = call(
            world,
            "re:sub",
            Args::new([
                text("^(RuntimeError|Exception|ValueError|HTTPStatusError):\\s*"),
                text(""),
                item(
                    world,
                    &text_,
                    &slice(world, Val::None, Val::Int(2000), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        cleaned = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "re:sub",
                            Args::new([text("\\s+"), text(" "), cleaned.clone()]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "rstrip",
                Args::new([text(".")]),
            )
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
            &Val::Int(180),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            cleaned = op(
                world,
                Op::Add,
                &world
                    .call(
                        &item(
                            world,
                            &cleaned,
                            &slice(world, Val::None, Val::Int(177), Val::None).await?,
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
        let mut message = world
            .call(
                &generic_failure_notice,
                "__call__",
                Args::new([job_name.clone(), job_id.clone(), cleaned.clone()]),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("no_agent")]))
                    .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "re:search",
                        Args::new([
                            text("cannot import name|modulenotfounderror|importerror"),
                            lower.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            let mut skew = Val::None;
            let mut done_5 = block(async {
                skew = call(
                    world,
                    "cron.scheduler:_detect_gateway_code_skew",
                    Args::default(),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        skew = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !skew.is_none() {
                let [part_7, part_8] = unpack(world, &skew).await?;
                let boot_rev = part_7;
                let disk_rev = part_8;
                message = change(world, Op::Add, &message, &{
                    let mut shown_9 = String::new();
                    shown_9
                        .push_str(" Likely cause: the gateway is running stale code (booted on ");
                    shown_9 += &shown(world, &boot_rev, ' ', "").await?;
                    shown_9.push_str(", disk is at ");
                    shown_9 += &shown(world, &disk_rev, ' ', "").await?;
                    shown_9.push_str(") — run `hermes gateway restart` to fix it.");
                    Val::from(shown_9)
                })
                .await?;
            }
        }
        Ok(message.clone())
    })
}

/// `cron.scheduler:_repeat_alert_withheld`
fn repeat_alert_withheld(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let incident = locals.take("incident");
        let hours = call(
            world,
            "cron.scheduler:_failure_repeat_alert_hours",
            Args::default(),
        )
        .await?;
        if ordered(world, &hours, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        let alerted_at = world
            .call(&incident, "get", Args::new([text("alerted_at")]))
            .await?;
        if !world.is_true(&alerted_at).await? {
            return Ok(Val::Bool(false));
        }
        let mut elapsed_seconds = Val::None;
        let mut last = Val::None;
        let mut done_1 = block(async {
            elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
            let ensure_aware = world.look_up("cron.jobs:_ensure_aware").await?;
            last = world
                .call(
                    &ensure_aware,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.look_up("cron.scheduler:datetime").await?,
                            "fromisoformat",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([alerted_at.clone()]),
                            )
                            .await?]),
                        )
                        .await?]),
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
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &elapsed_seconds,
                        "__call__",
                        Args::new([
                            call(world, "cron.scheduler:_hermes_now", Args::default()).await?,
                            last.clone(),
                        ]),
                    )
                    .await?,
                &op(world, Op::Mul, &hours, &Val::Int(3600)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `cron.scheduler:get_running_job_ids`
fn get_running_job_ids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("cron.scheduler:_running_job_ids").await?,
                                &world
                                    .call(
                                        &world
                                            .look_up("cron.scheduler:_running_fire_owners")
                                            .await?,
                                        "keys",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let key = thing_5;
                            all_3.push(item(world, &key, &Val::Int(1)).await?);
                        }
                        all_3
                    })]),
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

/// `cron.scheduler:get_running_job_details`
fn get_running_job_details(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = call(world, "time:time", Args::default()).await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([op(
                            world,
                            Op::Or,
                            &world.look_up("cron.scheduler:_running_job_ids").await?,
                            &world
                                .call(
                                    &world.look_up("cron.scheduler:_running_fire_owners").await?,
                                    "keys",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key = thing_5;
                    all_3.push({
                        let new_6 = NewDict::default();
                        new_6.put(text("job_id"), item(world, &key, &Val::Int(1)).await?);
                        new_6.put(
                            text("elapsed_s"),
                            if contains(
                                world,
                                &world.look_up("cron.scheduler:_running_since").await?,
                                &key,
                            )
                            .await?
                            {
                                call(
                                    world,
                                    "builtins:round",
                                    Args::new([
                                        op(
                                            world,
                                            Op::Sub,
                                            &now,
                                            &item(
                                                world,
                                                &world
                                                    .look_up("cron.scheduler:_running_since")
                                                    .await?,
                                                &key,
                                            )
                                            .await?,
                                        )
                                        .await?,
                                        Val::Int(1),
                                    ]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        );
                        new_6.put(
                            text("worker_pid"),
                            world
                                .call(
                                    &world.look_up("cron.scheduler:_running_worker_pids").await?,
                                    "get",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                        );
                        new_6.put(
                            text("restart_safe"),
                            Val::Bool(
                                contains(
                                    world,
                                    &world
                                        .look_up("cron.scheduler:_scope_isolated_job_ids")
                                        .await?,
                                    &key,
                                )
                                .await?,
                            ),
                        );
                        new_6.done()
                    });
                }
                all_3
            })));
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

/// `cron.scheduler:get_wedged_job_ids`
fn get_wedged_job_ids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.scheduler:_wedged_inflight_keys",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let key = thing_3;
                    all_1.push(item(world, &key, &Val::Int(1)).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `cron.scheduler:_wedged_inflight_keys`
fn wedged_inflight_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = call(world, "time:time", Args::default()).await?;
        let mut ages = Val::None;
        let mut allowances = Val::None;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            ages = {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler:_running_since").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key_2 = part_6;
                    let started = part_7;
                    if !(contains(
                        world,
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                        &key_2,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_3.put(key_2.clone(), op(world, Op::Sub, &now, &started).await?);
                }
                new_3.done()
            };
            allowances = {
                let new_8 = NewDict::default();
                let mut each_9 = Each::of(world, &ages).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let key_2 = thing_10;
                    if !(contains(
                        world,
                        &world.look_up("cron.scheduler:_running_allowance_s").await?,
                        &key_2,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_8.put(
                        key_2.clone(),
                        item(
                            world,
                            &world.look_up("cron.scheduler:_running_allowance_s").await?,
                            &key_2,
                        )
                        .await?,
                    );
                }
                new_8.done()
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&ages).await? {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let floor_seconds = op(
            world,
            Op::Mul,
            &call(
                world,
                "cron.scheduler:_inflight_min_allowance_minutes",
                Args::default(),
            )
            .await?,
            &Val::Float(60.0),
        )
        .await?;
        let unresolved = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(world, &ages).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let key_2 = thing_13;
                if !(!contains(world, &allowances, &key_2).await?) {
                    continue;
                }
                all_11.push(key_2.clone());
            }
            all_11
        });
        if world.is_true(&unresolved).await? {
            let mut by_id = NewDict::default().done();
            let scope_14 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
                by_id = {
                    let new_16 = NewDict::default();
                    let mut each_17 = Each::of(
                        world,
                        &world.call(&load_jobs, "__call__", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let j = thing_18;
                        new_16.put(
                            world.call(&j, "get", Args::new([text("id")])).await?,
                            j.clone(),
                        );
                    }
                    new_16.done()
                };
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_14, done_15).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let local_home = call(
                world,
                "cron.scheduler:hermes_home_key",
                Args::new([call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?]),
            )
            .await?;
            let scope_19 = world.look_up("cron.scheduler:_running_lock").await?;
            enter(world, &scope_19).await?;
            let done_20 = block(async {
                let mut each_21 = Each::of(world, &unresolved).await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let key = thing_22;
                    let mut allowance = floor_seconds.clone();
                    let local_job =
                        if equal(world, &item(world, &key, &Val::Int(0)).await?, &local_home)
                            .await?
                        {
                            world
                                .call(
                                    &by_id,
                                    "get",
                                    Args::new([item(world, &key, &Val::Int(1)).await?]),
                                )
                                .await?
                        } else {
                            Val::None
                        };
                    let interval_minutes = call(
                        world,
                        "cron.scheduler:_job_interval_minutes",
                        Args::new([{
                            let first_23 = local_job.clone();
                            if world.is_true(&first_23).await? {
                                first_23
                            } else {
                                NewDict::default().done()
                            }
                        }]),
                    )
                    .await?;
                    if world.is_true(&interval_minutes).await? {
                        allowance = call(
                            world,
                            "builtins:max",
                            Args::new([
                                allowance.clone(),
                                op(
                                    world,
                                    Op::Mul,
                                    &op(world, Op::Mul, &Val::Float(2.0), &interval_minutes)
                                        .await?,
                                    &Val::Float(60.0),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    }
                    put_item(world, &allowances, &key, allowance.clone()).await?;
                    if contains(
                        world,
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                        &key,
                    )
                    .await?
                    {
                        let new_24 = allowance.clone();
                        put_item(
                            world,
                            &world.look_up("cron.scheduler:_running_allowance_s").await?,
                            &key,
                            new_24,
                        )
                        .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_19, done_20).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_25 = Vec::new();
                let mut each_26 =
                    Each::of(world, &world.call(&ages, "items", Args::default()).await?).await?;
                while let Some(thing_27) = each_26.next(world).await? {
                    let [part_28, part_29] = unpack(world, &thing_27).await?;
                    let key_2 = part_28;
                    let age = part_29;
                    if !(ordered(
                        world,
                        &age,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([
                                item(world, &allowances, &key_2).await?,
                                floor_seconds.clone(),
                            ]),
                        )
                        .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_25.push(key_2.clone());
                }
                all_25
            })]),
        )
        .await
    })
}

/// `cron.scheduler:get_restart_wait_cron_counts`
fn get_restart_wait_cron_counts(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut wedged = call(
            world,
            "cron.scheduler:_wedged_inflight_keys",
            Args::default(),
        )
        .await?;
        let mut inflight = Val::None;
        let mut restart_safe = Val::None;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            inflight = op(
                world,
                Op::Or,
                &world.look_up("cron.scheduler:_running_job_ids").await?,
                &world
                    .call(
                        &world.look_up("cron.scheduler:_running_fire_owners").await?,
                        "keys",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            restart_safe = op(
                world,
                Op::Sub,
                &op(
                    world,
                    Op::And,
                    &world
                        .look_up("cron.scheduler:_scope_isolated_job_ids")
                        .await?,
                    &inflight,
                )
                .await?,
                &wedged,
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
        wedged = op(world, Op::And, &wedged, &inflight).await?;
        Ok({
            let new_3 = NewDict::default();
            new_3.put(
                text("awaitable"),
                call(
                    world,
                    "builtins:len",
                    Args::new([op(
                        world,
                        Op::Sub,
                        &op(world, Op::Sub, &inflight, &wedged).await?,
                        &restart_safe,
                    )
                    .await?]),
                )
                .await?,
            );
            new_3.put(
                text("wedged"),
                call(world, "builtins:len", Args::new([wedged.clone()])).await?,
            );
            new_3.put(
                text("restart_safe"),
                call(world, "builtins:len", Args::new([restart_safe.clone()])).await?,
            );
            new_3.done()
        })
    })
}

/// `cron.scheduler:is_job_running`
fn is_job_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let home = locals.take("home");
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([job_id.clone(), home.clone()]),
        )
        .await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                (contains(
                    world,
                    &world.look_up("cron.scheduler:_running_job_ids").await?,
                    &key,
                )
                .await?)
                    || (contains(
                        world,
                        &world.look_up("cron.scheduler:_running_fire_owners").await?,
                        &key,
                    )
                    .await?),
            )));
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

/// `cron.scheduler:_note_restart_safe_waiter`
fn note_restart_safe_waiter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let restart_safe = locals.take("restart_safe");
        if world.is_true(&restart_safe).await? {
            let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world
                    .call(
                        &world
                            .look_up("cron.scheduler:_restart_safe_waiter_job_ids")
                            .await?,
                        "add",
                        Args::new([call(
                            world,
                            "cron.scheduler:_inflight_key",
                            Args::new([job_id.clone()]),
                        )
                        .await?]),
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
        Ok(Val::None)
    })
}

/// `cron.scheduler:_record_external_cron_worker`
fn record_external_cron_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let pid = locals.take("pid");
        let scope_isolated = locals.take("scope_isolated");
        let executes_in_worker = locals.take("executes_in_worker");
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([job_id.clone()]),
        )
        .await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let new_5 = call(world, "builtins:int", Args::new([pid.clone()])).await?;
                put_item(
                    world,
                    &world.look_up("cron.scheduler:_running_worker_pids").await?,
                    &key,
                    new_5,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if world.is_true(&scope_isolated).await? && world.is_true(&executes_in_worker).await? {
                world
                    .call(
                        &world
                            .look_up("cron.scheduler:_scope_isolated_job_ids")
                            .await?,
                        "add",
                        Args::new([key.clone()]),
                    )
                    .await?;
            }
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

/// `cron.scheduler:try_register_running_job`
fn try_register_running_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let owner = locals.take("owner");
        let future = locals.take("future");
        let retirement = world
            .look_up("hermes_cli.backend_retirement:retirement")
            .await?;
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([
                job_id.clone(),
                call(
                    world,
                    "cron.scheduler:_remember_inflight_home",
                    Args::new([
                        call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let scope_1 = world.call(&retirement, "work", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let admitted = entered_3;
            let scope_4 = world.look_up("cron.scheduler:_running_lock").await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                if !world.is_true(&admitted).await?
                    || (contains(
                        world,
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                        &key,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world
                    .call(
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                        "add",
                        Args::new([key.clone()]),
                    )
                    .await?;
                let new_6 = call(world, "time:time", Args::default()).await?;
                put_item(
                    world,
                    &world.look_up("cron.scheduler:_running_since").await?,
                    &key,
                    new_6,
                )
                .await?;
                let new_7 = future.clone();
                put_item(
                    world,
                    &world.look_up("cron.scheduler:_running_futures").await?,
                    &key,
                    new_7,
                )
                .await?;
                let new_8 = owner.clone();
                put_item(
                    world,
                    &world
                        .look_up("cron.scheduler:_running_registration_owners")
                        .await?,
                    &key,
                    new_8,
                )
                .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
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

/// `cron.scheduler:release_running_job`
fn release_running_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let home = locals.take("home");
        let owner = locals.take("owner");
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([job_id.clone(), home.clone()]),
        )
        .await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !owner.is_none()
                && (!is_same(
                    &world
                        .call(
                            &world
                                .look_up("cron.scheduler:_running_registration_owners")
                                .await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    &owner,
                ))
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &world
                        .look_up("cron.scheduler:_running_registration_owners")
                        .await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.look_up("cron.scheduler:_running_job_ids").await?,
                    "discard",
                    Args::new([key.clone()]),
                )
                .await?;
            world
                .call(
                    &world.look_up("cron.scheduler:_running_since").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.look_up("cron.scheduler:_running_allowance_s").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.look_up("cron.scheduler:_running_futures").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.look_up("cron.scheduler:_running_worker_pids").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler:_scope_isolated_job_ids")
                        .await?,
                    "discard",
                    Args::new([key.clone()]),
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

/// `cron.scheduler:_cron_interval_minutes`
fn cron_interval_minutes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expr = locals.take("expr");
        if contains(
            world,
            &world.look_up("cron.scheduler:_cron_interval_cache").await?,
            &expr,
        )
        .await?
        {
            return item(
                world,
                &world.look_up("cron.scheduler:_cron_interval_cache").await?,
                &expr,
            )
            .await;
        }
        let mut result = Val::None;
        let mut ok_ = Val::Bool(false);
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let ensure_croniter = world.look_up("cron.jobs:_ensure_croniter").await?;
            ok_ = world
                .call(&ensure_croniter, "__call__", Args::default())
                .await?;
            if world.is_true(&ok_).await? {
                let croniter = world.look_up("cron.jobs:croniter").await?;
                let datetime = world.look_up("datetime:datetime").await?;
                if !croniter.is_none() {
                    let base = world.call(&datetime, "now", Args::default()).await?;
                    let it = world
                        .call(
                            &croniter,
                            "__call__",
                            Args::new([expr.clone(), base.clone()]),
                        )
                        .await?;
                    let first = world
                        .call(&it, "get_next", Args::new([datetime.clone()]))
                        .await?;
                    let second = world
                        .call(&it, "get_next", Args::new([datetime.clone()]))
                        .await?;
                    let gap = op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &op(world, Op::Sub, &second, &first).await?,
                                "total_seconds",
                                Args::default(),
                            )
                            .await?,
                        &Val::Float(60.0),
                    )
                    .await?;
                    result =
                        if ordered(world, &gap, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                            gap.clone()
                        } else {
                            Val::None
                        };
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !result.is_none() || world.is_true(&ok_).await? {
            let new_3 = result.clone();
            put_item(
                world,
                &world.look_up("cron.scheduler:_cron_interval_cache").await?,
                &expr,
                new_3,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `cron.scheduler:_job_interval_minutes`
fn job_interval_minutes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut schedule = world
                .call(&job, "get", Args::new([text("schedule")]))
                .await?;
            if world
                .is_instance(&schedule, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&schedule, "strip", Args::default()).await?)
                    .await?
            {
                let parse_schedule = world.look_up("cron.jobs:parse_schedule").await?;
                schedule = {
                    let first_3 = world
                        .call(&parse_schedule, "__call__", Args::new([schedule.clone()]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                };
            }
            if world
                .is_instance(&schedule, &world.name("builtins:dict")?)
                .await?
            {
                let kind = world
                    .call(&schedule, "get", Args::new([text("kind")]))
                    .await?;
                if equal(world, &kind, &text("interval")).await? {
                    let minutes = world
                        .call(&schedule, "get", Args::new([text("minutes")]))
                        .await?;
                    return Ok(Flow::Return(if world.is_true(&minutes).await? {
                        call(world, "builtins:float", Args::new([minutes.clone()])).await?
                    } else {
                        Val::None
                    }));
                }
                if equal(world, &kind, &text("cron")).await? {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "cron.scheduler:_cron_interval_minutes",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(&schedule, "get", Args::new([text("expr")]))
                                        .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?]),
                        )
                        .await?,
                    ));
                }
            }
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

/// `cron.scheduler:get_inflight_guard_stats`
fn get_inflight_guard_stats(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = call(world, "time:time", Args::default()).await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let new_3 = NewDict::default();
                new_3.put(
                    text("running"),
                    call(
                        world,
                        "builtins:sorted",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &world.look_up("cron.scheduler:_running_job_ids").await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let key = thing_6;
                                all_4.push(item(world, &key, &Val::Int(1)).await?);
                            }
                            all_4
                        })]),
                    )
                    .await?,
                );
                new_3.put(text("running_ages_seconds"), {
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &world
                            .call(
                                &world.look_up("cron.scheduler:_running_since").await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let key = part_10;
                        let started = part_11;
                        new_7.put(
                            item(world, &key, &Val::Int(1)).await?,
                            call(
                                world,
                                "builtins:round",
                                Args::new([op(world, Op::Sub, &now, &started).await?, Val::Int(1)]),
                            )
                            .await?,
                        );
                    }
                    new_7.done()
                });
                new_3.put(
                    text("forced_releases"),
                    world
                        .look_up("cron.scheduler:_forced_release_count")
                        .await?,
                );
                new_3.put(
                    text("recent_forced_releases"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.look_up("cron.scheduler:_forced_releases").await?]),
                    )
                    .await?,
                );
                new_3.done()
            }));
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

/// `cron.scheduler:sweep_stale_inflight`
fn sweep_stale_inflight(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let due_jobs = locals.take("due_jobs");
        let by_id = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &{
                let first_4 = due_jobs.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let j = thing_3;
                if !(world.is_instance(&j, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                new_1.put(
                    world.call(&j, "get", Args::new([text("id")])).await?,
                    j.clone(),
                );
            }
            new_1.done()
        };
        let floor_seconds = op(
            world,
            Op::Mul,
            &call(
                world,
                "cron.scheduler:_inflight_min_allowance_minutes",
                Args::default(),
            )
            .await?,
            &Val::Float(60.0),
        )
        .await?;
        let now = call(world, "time:time", Args::default()).await?;
        let stale = list(vec![]);
        let terminal_states = world.look_up("cron.executions:_TERMINAL_STATES").await?;
        let latest = call(
            world,
            "cron.scheduler:_latest_executions_for_releasable_claims",
            Args::default(),
        )
        .await?;
        let local_home = call(
            world,
            "cron.scheduler:hermes_home_key",
            Args::new([call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?]),
        )
        .await?;
        let intervals = {
            let new_5 = NewDict::default();
            let mut each_6 =
                Each::of(world, &world.call(&by_id, "items", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let jid = part_8;
                let j = part_9;
                new_5.put(
                    jid.clone(),
                    call(
                        world,
                        "cron.scheduler:_job_interval_minutes",
                        Args::new([j.clone()]),
                    )
                    .await?,
                );
            }
            new_5.done()
        };
        let mut job_id = Val::None;
        let mut age = Val::None;
        let mut allowance = Val::None;
        let mut fut = Val::None;
        let scope_10 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            let mut reason = Val::None;
            let mut each_12 = Each::of(
                world,
                &list({
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(
                        world,
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                    )
                    .await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let k = thing_16;
                        if !(equal(world, &item(world, &k, &Val::Int(0)).await?, &local_home)
                            .await?)
                        {
                            continue;
                        }
                        all_14.push(k.clone());
                    }
                    all_14
                }),
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let key = thing_13;
                job_id = item(world, &key, &Val::Int(1)).await?;
                let started = world
                    .call(
                        &world.look_up("cron.scheduler:_running_since").await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?;
                if started.is_none() {
                    let new_17 = now.clone();
                    put_item(
                        world,
                        &world.look_up("cron.scheduler:_running_since").await?,
                        &key,
                        new_17,
                    )
                    .await?;
                    continue;
                }
                age = op(world, Op::Sub, &now, &started).await?;
                let interval_minutes = world
                    .call(&intervals, "get", Args::new([job_id.clone()]))
                    .await?;
                allowance = floor_seconds.clone();
                if world.is_true(&interval_minutes).await? {
                    allowance = call(
                        world,
                        "builtins:max",
                        Args::new([
                            allowance.clone(),
                            op(
                                world,
                                Op::Mul,
                                &op(world, Op::Mul, &Val::Float(2.0), &interval_minutes).await?,
                                &Val::Float(60.0),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                }
                fut = world
                    .call(
                        &world.look_up("cron.scheduler:_running_futures").await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?;
                if is_same(
                    &fut,
                    &world.look_up("cron.scheduler:_FUTURE_PENDING").await?,
                ) {
                } else if !fut.is_none()
                    && !(world
                        .is_true(&world.call(&fut, "done", Args::default()).await?)
                        .await?)
                {
                    continue;
                }
                let latest_2 = world
                    .call(&latest, "get", Args::new([job_id.clone()]))
                    .await?;
                if !latest_2.is_none()
                    && (contains(
                        world,
                        &terminal_states,
                        &world
                            .call(&latest_2, "get", Args::new([text("status")]))
                            .await?,
                    )
                    .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.scheduler:_row_belongs_to_claim",
                                Args::new([latest_2.clone(), started.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    reason = text("ledger-terminal");
                } else if ordered(world, &age, &allowance, std::cmp::Ordering::is_ge).await? {
                    reason = text("age");
                } else {
                    continue;
                }
                world
                    .call(
                        &world
                            .look_up("cron.scheduler:_running_registration_owners")
                            .await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
                world
                    .call(
                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                        "discard",
                        Args::new([key.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &world.look_up("cron.scheduler:_running_since").await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
                world
                    .call(
                        &world.look_up("cron.scheduler:_running_allowance_s").await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
                world
                    .call(
                        &world.look_up("cron.scheduler:_running_futures").await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
                put_global(
                    world,
                    "cron.scheduler",
                    "_forced_release_count",
                    change(
                        world,
                        Op::Add,
                        &world
                            .look_up("cron.scheduler:_forced_release_count")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                world
                    .call(
                        &stale,
                        "append",
                        Args::new([Val::tuple([
                            job_id.clone(),
                            age.clone(),
                            allowance.clone(),
                            fut.clone(),
                            reason.clone(),
                        ])]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_18 = Each::of(world, &stale).await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21, part_22, part_23, part_24] = unpack(world, &thing_19).await?;
            job_id = part_20;
            age = part_21;
            allowance = part_22;
            fut = part_23;
            let reason_2 = part_24;
            call(
                world,
                "cron.scheduler:_record_stale_release",
                Args::new([
                    {
                        let first_25 = world
                            .call(&by_id, "get", Args::new([job_id.clone()]))
                            .await?;
                        if world.is_true(&first_25).await? {
                            first_25
                        } else {
                            NewDict::default().done()
                        }
                    },
                    job_id.clone(),
                    age.clone(),
                    allowance.clone(),
                    fut.clone(),
                    reason_2.clone(),
                ]),
            )
            .await?;
        }
        Ok(list({
            let mut all_26 = Vec::new();
            let mut each_27 = Each::of(world, &stale).await?;
            while let Some(thing_28) = each_27.next(world).await? {
                let s = thing_28;
                all_26.push(item(world, &s, &Val::Int(0)).await?);
            }
            all_26
        }))
    })
}

/// `cron.scheduler:mark_running_jobs_interrupted`
fn mark_running_jobs_interrupted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let only_owners = locals.take("only_owners");
        let mut active_fires = Val::None;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let restart_safe_waiters = call(
                world,
                "builtins:set",
                Args::new([world
                    .look_up("cron.scheduler:_restart_safe_waiter_job_ids")
                    .await?]),
            )
            .await?;
            active_fires = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler:_running_fire_owners").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key_2 = part_6;
                    let executions = part_7;
                    if !(!contains(world, &restart_safe_waiters, &key_2).await?) {
                        continue;
                    }
                    let mut each_8 = Each::of(
                        world,
                        &world.call(&executions, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let token = part_10;
                        let [part_12, part_13] = unpack(world, &part_11).await?;
                        let owner = part_12;
                        let profile_home_2 = part_13;
                        all_3.push(Val::tuple([
                            token.clone(),
                            key_2.clone(),
                            owner.clone(),
                            profile_home_2.clone(),
                        ]));
                    }
                }
                all_3
            });
            if !only_owners.is_none() {
                active_fires = list({
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(world, &active_fires).await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let fire = thing_16;
                        if !(contains(
                            world,
                            &only_owners,
                            &Val::tuple([
                                item(
                                    world,
                                    &item(world, &fire, &Val::Int(1)).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                item(world, &fire, &Val::Int(2)).await?,
                            ]),
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_14.push(fire.clone());
                    }
                    all_14
                });
            }
            let registered_keys = set(world, {
                let mut all_17 = Vec::new();
                let mut each_18 = Each::of(world, &active_fires).await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    let [part_20, part_21, part_22, part_23] = unpack(world, &thing_19).await?;
                    let _t = part_20;
                    let key_2 = part_21;
                    let _o = part_22;
                    let _p = part_23;
                    all_17.push(key_2.clone());
                }
                all_17
            })
            .await?;
            if only_owners.is_none() {
                world
                    .call(
                        &active_fires,
                        "extend",
                        Args::new([list({
                            let mut all_24 = Vec::new();
                            let mut each_25 = Each::of(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &op(
                                        world,
                                        Op::Sub,
                                        &world.look_up("cron.scheduler:_running_job_ids").await?,
                                        &registered_keys,
                                    )
                                    .await?,
                                    &restart_safe_waiters,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_26) = each_25.next(world).await? {
                                let key_2 = thing_26;
                                all_24.push(Val::tuple([
                                    Val::None,
                                    key_2.clone(),
                                    Val::None,
                                    call(
                                        world,
                                        "cron.scheduler:_inflight_home_path",
                                        Args::new([item(world, &key_2, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                                ]));
                            }
                            all_24
                        })]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                    "update",
                    Args::new([list({
                        let mut all_27 = Vec::new();
                        let mut each_28 = Each::of(world, &active_fires).await?;
                        while let Some(thing_29) = each_28.next(world).await? {
                            let [part_30, part_31, part_32, part_33] =
                                unpack(world, &thing_29).await?;
                            let token = part_30;
                            let key_2 = part_31;
                            let _owner = part_32;
                            let _profile_home_2 = part_33;
                            all_27.push(if !token.is_none() {
                                token.clone()
                            } else {
                                key_2.clone()
                            });
                        }
                        all_27
                    })]),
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
        let marked = list(vec![]);
        let mut e = Val::None;
        let mut each_34 = Each::of(world, &active_fires).await?;
        while let Some(thing_35) = each_34.next(world).await? {
            let [part_36, part_37, part_38, part_39] = unpack(world, &thing_35).await?;
            let _token = part_36;
            let key = part_37;
            let fire_owner = part_38;
            let profile_home = part_39;
            let job_id = item(world, &key, &Val::Int(1)).await?;
            if !world.is_true(&fire_owner).await? {
                world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Job '%s' interrupted before its durable fire owner was registered; leaving persisted state untouched"), job_id.clone()])).await?;
                world
                    .call(&marked, "append", Args::new([job_id.clone()]))
                    .await?;
                continue;
            }
            let mut done_40 = block(async {
                let scope_41 = call(
                    world,
                    "cron.scheduler:use_cron_store",
                    Args::new([profile_home.clone()]),
                )
                .await?;
                enter(world, &scope_41).await?;
                let done_42 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "cron.scheduler:mark_job_run",
                                Args::new([job_id.clone(), Val::Bool(false), reason.clone()])
                                    .with("expected_fire_owner", fire_owner.clone()),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world
                            .call(&marked, "append", Args::new([job_id.clone()]))
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_41, done_42).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_43) = &done_40 {
                let error_43 = error_43.clone();
                if takes(world, &error_43, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_43.clone());
                    done_40 = block(async {
                        world
                            .call(
                                &world.look_up("cron.scheduler:logger").await?,
                                "warning",
                                Args::new([
                                    text("Failed to mark job %s interrupted: %s"),
                                    job_id.clone(),
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_40? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(marked.clone())
    })
}

/// `cron.scheduler:_is_interrupted`
fn is_interrupted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let token = locals.take("token");
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([job_id.clone()]),
        )
        .await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !token.is_none()
                && (contains(
                    world,
                    &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                    &token,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            return Ok(Flow::Return(Val::Bool(
                contains(
                    world,
                    &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                    &key,
                )
                .await?,
            )));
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

/// `cron.scheduler:_consume_interrupted_flag`
fn consume_interrupted_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let token = locals.take("token");
        let key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([job_id.clone()]),
        )
        .await?;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut hit = Val::Bool(false);
            if !token.is_none()
                && (contains(
                    world,
                    &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                    &token,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                        "discard",
                        Args::new([token.clone()]),
                    )
                    .await?;
                hit = Val::Bool(true);
            }
            if contains(
                world,
                &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                &key,
            )
            .await?
            {
                world
                    .call(
                        &world.look_up("cron.scheduler:_interrupted_job_ids").await?,
                        "discard",
                        Args::new([key.clone()]),
                    )
                    .await?;
                hit = Val::Bool(true);
            }
            return Ok(Flow::Return(hit.clone()));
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

/// `cron.scheduler:_get_hermes_home`
fn get_hermes_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world.look_up("cron.scheduler:_hermes_home").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "cron.scheduler:get_hermes_home", Args::default()).await?
            }
        })
    })
}

/// `cron.scheduler:_is_fd_exhaustion`
fn is_fd_exhaustion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if world
            .is_instance(&exc, &world.name("builtins:OSError")?)
            .await?
            && (contains(
                world,
                &Val::tuple([
                    world.look_up("errno:EMFILE").await?,
                    world.look_up("errno:ENFILE").await?,
                ]),
                &world.get(&exc, "errno").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "cron.scheduler:_is_fd_exhaustion_text",
            Args::new([call(world, "builtins:str", Args::new([exc.clone()])).await?]),
        )
        .await
    })
}

/// `cron.scheduler:drain_delivery_queue`
fn drain_delivery_queue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapters = locals.shared("adapters");
        let loop_ = locals.shared("loop");
        let path = world.look_up("cron.delivery_queue:_path").await?;
        let drain = world.look_up("cron.delivery_queue:drain").await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&path, "__call__", Args::default()).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let send = world.closure(
            "cron.scheduler:drain_delivery_queue.<locals>.send",
            &[],
            drain_delivery_queue_send,
            vec![
                Param {
                    name: "queued_job",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "queued_content",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "queued_for_failure",
                    kind: "",
                    default: None,
                },
            ],
            &[("adapters", &adapters), ("loop", &loop_)],
        );
        world
            .call(&drain, "__call__", Args::new([send.clone()]))
            .await
    })
}

/// `cron.scheduler:drain_delivery_queue.<locals>.send`
fn drain_delivery_queue_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let queued_job = locals.take("queued_job");
        let queued_content = locals.take("queued_content");
        let queued_for_failure = locals.take("queued_for_failure");
        let adapters = locals.shared("adapters");
        let loop_ = locals.shared("loop");
        let error = call(
            world,
            "cron.scheduler:_deliver_result",
            Args::new([queued_job.clone(), queued_content.clone()])
                .with("adapters", adapters.get())
                .with("loop", loop_.get())
                .with("for_failure", queued_for_failure.clone()),
        )
        .await?;
        if !world.is_true(&error).await?
            && world.is_true(&queued_for_failure).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &queued_job,
                            "get",
                            Args::new([text("_notification_all_targets_suppressed")]),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "cron.scheduler:_mark_incident_alerted",
                Args::new([world
                    .call(
                        &queued_job,
                        "get",
                        Args::new([text("_failure_incident_id")]),
                    )
                    .await?]),
            )
            .await?;
        }
        Ok(error.clone())
    })
}

/// `cron.scheduler:_run_with_fire_claim_heartbeat`
fn run_with_fire_claim_heartbeat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let run = locals.take("run");
        let claim = world
            .call(&job.get(), "get", Args::new([text("fire_claim")]))
            .await?;
        let owner = Shared::of(
            if world
                .is_instance(&claim, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world.call(&claim, "get", Args::new([text("by")])).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?
            } else {
                text("")
            },
        );
        if !world.is_true(&owner.get()).await? {
            return world.call(&run, "__call__", Args::new([Val::None])).await;
        }
        let job_id = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([{
                    let first_2 = world
                        .call(&job.get(), "get", Args::new([text("id")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?,
        );
        let stop = Shared::of(call(world, "threading:Event", Args::default()).await?);
        let lost_ownership = Shared::of(call(world, "threading:Event", Args::default()).await?);
        let finish_unstarted = world.closure(
            "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._finish_unstarted",
            &[],
            run_with_fire_claim_heartbeat_finish_unstarted,
            vec![Param {
                name: "error",
                kind: "",
                default: None,
            }],
            &[("job", &job), ("job_id", &job_id)],
        );
        let mut owns_fire_claim = Val::None;
        let mut done_3 = block(async {
            owns_fire_claim = call(
                world,
                "cron.scheduler:heartbeat_fire_claim",
                Args::new([job_id.get()]).with("expected_owner", owner.get()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Job '%s': initial fire_claim validation failed"), job_id.get()]).with("exc_info", error_4.clone())).await?;
world.call(&finish_unstarted, "__call__", Args::new([text("Fire claim ownership could not be validated before execution started.")])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if matches!(owns_fire_claim.clone(), Val::Bool(false)) {
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "warning",
                    Args::new([
                        text("Job '%s': fire claim ownership was already lost before execution"),
                        job_id.get(),
                    ]),
                )
                .await?;
            world
                .call(
                    &finish_unstarted,
                    "__call__",
                    Args::new([text("Fire claim ownership lost before execution started.")]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let heartbeat_loop = world.closure(
            "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._heartbeat_loop",
            &[],
            run_with_fire_claim_heartbeat_heartbeat_loop,
            vec![],
            &[
                ("job_id", &job_id),
                ("lost_ownership", &lost_ownership),
                ("owner", &owner),
                ("stop", &stop),
            ],
        );
        let heartbeat_thread = call(
            world,
            "cron.scheduler:_start_heartbeat_thread",
            Args::new([
                heartbeat_loop.clone(),
                text("cron-fire-claim-heartbeat"),
                world.closure(
                    "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>.<lambda>",
                    &[],
                    run_with_fire_claim_heartbeat_lambda,
                    vec![Param {
                        name: "exc",
                        kind: "",
                        default: None,
                    }],
                    &[("job_id", &job_id)],
                ),
            ]),
        )
        .await?;
        if heartbeat_thread.is_none() {
            world
                .call(
                    &finish_unstarted,
                    "__call__",
                    Args::new([text(
                        "Fire claim heartbeat could not be started; execution was not run.",
                    )]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&run, "__call__", Args::new([lost_ownership.get()]))
                    .await?,
            ));
        })
        .await;
        let end_6 = block(async {
            world.call(&stop.get(), "set", Args::default()).await?;
            world
                .call(
                    &heartbeat_thread,
                    "join",
                    Args::default().with("timeout", Val::Float(1.0)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_6 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._finish_unstarted`
fn run_with_fire_claim_heartbeat_finish_unstarted(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let job = locals.shared("job");
        let job_id = locals.shared("job_id");
        let execution_id = world
            .call(&job.get(), "get", Args::new([text("execution_id")]))
            .await?;
        if !world.is_true(&execution_id).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "cron.scheduler:finish_lost_execution",
                Args::new([execution_id.clone(), error.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': failed to close unstarted execution ledger row"),
                                job_id.get(),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._heartbeat_loop`
fn run_with_fire_claim_heartbeat_heartbeat_loop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.shared("job_id");
        let lost_ownership = locals.shared("lost_ownership");
        let owner = locals.shared("owner");
        let stop = locals.shared("stop");
        let mut last_confirmed = call(world, "time:monotonic", Args::default()).await?;
        while !(world
            .is_true(
                &world
                    .call(
                        &stop.get(),
                        "wait",
                        Args::new([world
                            .look_up("cron.scheduler:_RUN_CLAIM_HEARTBEAT_SECONDS")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let mut done_1 = block(async {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler:heartbeat_fire_claim",
                            Args::new([job_id.get()]).with("expected_owner", owner.get()),
                        )
                        .await?,
                    )
                    .await?)
                {
                    if world
                        .is_true(
                            &call(
                                world,
                                "cron.scheduler:self_removal_delivery_allowed",
                                Args::new([job_id.get()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Continue);
                    }
                    if world
                        .is_true(
                            &world
                                .call(
                                    &stop.get(),
                                    "wait",
                                    Args::new([world
                                        .look_up("cron.scheduler:_FIRE_CLAIM_MISS_CONFIRM_SECONDS")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "cron.scheduler:heartbeat_fire_claim",
                                    Args::new([job_id.get()]).with("expected_owner", owner.get()),
                                )
                                .await?,
                            )
                            .await?
                    {
                        last_confirmed = call(world, "time:monotonic", Args::default()).await?;
                        return Ok(Flow::Continue);
                    }
                    world
                        .call(&lost_ownership.get(), "set", Args::default())
                        .await?;
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': fire claim ownership lost; interrupting stale run"),
                                job_id.get(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                }
                last_confirmed = call(world, "time:monotonic", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
world.call(&world.look_up("cron.scheduler:logger").await?, "debug", Args::new([text("Job '%s': fire_claim heartbeat failed"), job_id.get()]).with("exc_info", error_2.clone())).await?;
if ordered(world, &op(world, Op::Sub, &call(world, "time:monotonic", Args::default()).await?, &last_confirmed).await?, &world.look_up("cron.scheduler:_FIRE_CLAIM_HEARTBEAT_GRACE_SECONDS").await?, std::cmp::Ordering::is_ge).await? {
world.call(&lost_ownership.get(), "set", Args::default()).await?;
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Job '%s': fire_claim could not be renewed within %.1fs; interrupting uncertain run"), job_id.get(), world.look_up("cron.scheduler:_FIRE_CLAIM_HEARTBEAT_GRACE_SECONDS").await?])).await?;
return Ok(Flow::Return(Val::None));
}
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_run_with_fire_claim_heartbeat.<locals>.<lambda>`
fn run_with_fire_claim_heartbeat_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let job_id = locals.shared("job_id");
        Ok(world
            .call(
                &world.look_up("cron.scheduler:logger").await?,
                "warning",
                Args::new([
                    text("Job '%s': could not start fire_claim heartbeat"),
                    job_id.get(),
                ])
                .with("exc_info", exc.clone()),
            )
            .await?)
    })
}

/// `cron.scheduler:run_one_job`
fn run_one_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let adapters = locals.shared("adapters");
        let loop_ = locals.shared("loop");
        let verbose = locals.shared("verbose");
        let extra_prompt = locals.shared("extra_prompt");
        let cancel_event = locals.shared("cancel_event");
        if !(world
            .is_true(
                &world
                    .call(&job.get(), "get", Args::new([text("execution_id")]))
                    .await?,
            )
            .await?)
        {
            let execution = call(
                world,
                "cron.scheduler:create_execution",
                Args::new([item(world, &job.get(), &text("id")).await?])
                    .with("source", text("direct"))
                    .with(
                        "scheduled_instant",
                        world
                            .call(&job.get(), "get", Args::new([text("_scheduled_instant")]))
                            .await?,
                    ),
            )
            .await?;
            let new_1 = item(world, &execution, &text("id")).await?;
            put_item(world, &job.get(), &text("execution_id"), new_1).await?;
        }
        let execution_id = call(
            world,
            "builtins:str",
            Args::new([item(world, &job.get(), &text("execution_id")).await?]),
        )
        .await?;
        call(
            world,
            "cron.scheduler:note_cron_execution",
            Args::new([job.get()]),
        )
        .await?;
        let external_owner = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("_HERMES_CRON_EXTERNAL_WORKER")]),
                )
                .await?,
                &execution_id,
            )
            .await?,
        );
        let mut claim = Val::None;
        if !world.is_true(&external_owner).await? {
            let mut handed_off = Val::None;
            let mut record_unknown_worker_outcome = Val::None;
            let mut done_2 = block(async {
                handed_off = call(
                    world,
                    "cron.scheduler:_launch_external_cron_worker",
                    Args::new([job.get()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    let handoff_error = Val::from(error_3.clone());
                    done_2 = block(async {
                        let post_handoff = Val::Bool(
                            world
                                .is_instance(
                                    &handoff_error,
                                    &world
                                        .look_up("cron.scheduler:_ExternalWorkerPostHandoffError")
                                        .await?,
                                )
                                .await?,
                        );
                        let stage = if world.is_true(&post_handoff).await? {
                            text("failed after handoff")
                        } else {
                            text("dispatch failed")
                        };
                        let error = {
                            let mut shown_4 = String::new();
                            shown_4.push_str("Restart-safe cron worker ");
                            shown_4 += &shown(world, &stage, ' ', "").await?;
                            shown_4.push_str(": ");
                            shown_4 += &shown(world, &handoff_error, ' ', "").await?;
                            Val::from(shown_4)
                        };
                        if world.is_true(&post_handoff).await? {
                            record_unknown_worker_outcome = world
                                .look_up(
                                    "cron.scheduler_worker_failure:record_unknown_worker_outcome",
                                )
                                .await?;
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &record_unknown_worker_outcome,
                                            "__call__",
                                            Args::new([job.get()])
                                                .with(
                                                    "error",
                                                    call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([handoff_error.clone()]),
                                                    )
                                                    .await?,
                                                )
                                                .with("adapters", adapters.get())
                                                .with("loop", loop_.get()),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                return Ok(Flow::Return(Val::Bool(true)));
                            }
                        }
                        world
                            .call(
                                &world.look_up("cron.scheduler:logger").await?,
                                "error",
                                Args::new([
                                    text("Job '%s': %s"),
                                    item(world, &job.get(), &text("id")).await?,
                                    error.clone(),
                                ]),
                            )
                            .await?;
                        claim = world
                            .call(&job.get(), "get", Args::new([text("fire_claim")]))
                            .await?;
                        let owner = if world
                            .is_instance(&claim, &world.name("builtins:dict")?)
                            .await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_5 =
                                        world.call(&claim, "get", Args::new([text("by")])).await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?
                        } else {
                            text("")
                        };
                        let value_6 = Val::None;
                        let mut delivery_error = value_6.clone();
                        let mut delivery_outcome = value_6.clone();
                        let done_7 = block(async {
                            if !world.is_true(&post_handoff).await? {
                                let scope_8 = call(
                                    world,
                                    "cron.scheduler:_fire_secret_scope",
                                    Args::default(),
                                )
                                .await?;
                                enter(world, &scope_8).await?;
                                let done_9 = block(async {
                                    let [part_10, part_11] = unpack(
                                        world,
                                        &call(
                                            world,
                                            "cron.scheduler:_deliver_crash_failure",
                                            Args::new([job.get(), error.clone()])
                                                .with("adapters", adapters.get())
                                                .with("loop", loop_.get()),
                                        )
                                        .await?,
                                    )
                                    .await?;
                                    delivery_error = part_10;
                                    delivery_outcome = part_11;
                                    Ok(Flow::Next)
                                })
                                .await;
                                match leave(world, &scope_8, done_9).await? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                            }
                            let is_retry_run =
                                world.look_up("cron.unreachable_retry:is_retry_run").await?;
                            call(
                                world,
                                "cron.scheduler:mark_job_run",
                                Args::new([
                                    item(world, &job.get(), &text("id")).await?,
                                    Val::Bool(false),
                                    error.clone(),
                                ])
                                .with("delivery_error", delivery_error.clone())
                                .all_named(
                                    &if world.is_true(&owner).await? {
                                        {
                                            let new_12 = NewDict::default();
                                            new_12.put(text("expected_fire_owner"), owner.clone());
                                            new_12.done()
                                        }
                                    } else {
                                        NewDict::default().done()
                                    },
                                    world,
                                )
                                .await?
                                .all_named(
                                    &if world
                                        .is_true(
                                            &world
                                                .call(
                                                    &is_retry_run,
                                                    "__call__",
                                                    Args::new([job.get()]),
                                                )
                                                .await?,
                                        )
                                        .await?
                                    {
                                        {
                                            let new_13 = NewDict::default();
                                            new_13.put(text("ladder_rung"), Val::Bool(true));
                                            new_13.done()
                                        }
                                    } else {
                                        NewDict::default().done()
                                    },
                                    world,
                                )
                                .await?,
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        let end_14 = block(async {
                            call(
                                world,
                                "cron.scheduler:finish_execution",
                                Args::new([execution_id.clone()])
                                    .with("success", Val::Bool(false))
                                    .with("error", error.clone())
                                    .with("delivery_outcome", delivery_outcome.clone()),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await?;
                        match end_14 {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        match done_7? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&handed_off).await? {
                record_unknown_worker_outcome = world
                    .look_up("cron.scheduler_worker_failure:record_unknown_worker_outcome")
                    .await?;
                world
                    .call(
                        &record_unknown_worker_outcome,
                        "__call__",
                        Args::new([job.get()])
                            .with("adapters", adapters.get())
                            .with("loop", loop_.get()),
                    )
                    .await?;
                return Ok(Val::Bool(true));
            }
        }
        if extra_prompt.get().is_none() {
            let stamped = world
                .call(&job.get(), "get", Args::new([text("manual_run_prompt")]))
                .await?;
            if world.is_true(&stamped).await?
                && world
                    .is_true(
                        &world
                            .call(&job.get(), "get", Args::new([text("manual_run_at")]))
                            .await?,
                    )
                    .await?
            {
                extra_prompt.set(call(world, "builtins:str", Args::new([stamped.clone()])).await?);
            }
        }
        claim = world
            .call(&job.get(), "get", Args::new([text("fire_claim")]))
            .await?;
        let fire_owner = if world
            .is_instance(&claim, &world.name("builtins:dict")?)
            .await?
        {
            call(
                world,
                "builtins:str",
                Args::new([{
                    let first_15 = world.call(&claim, "get", Args::new([text("by")])).await?;
                    if world.is_true(&first_15).await? {
                        first_15
                    } else {
                        text("")
                    }
                }]),
            )
            .await?
        } else {
            text("")
        };
        let execution_token = Shared::of(call(world, "builtins:object", Args::default()).await?);
        let profile_home = world
            .call(
                &call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let fire_key = call(
            world,
            "cron.scheduler:_inflight_key",
            Args::new([item(world, &job.get(), &text("id")).await?]),
        )
        .await?;
        let scope_16 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_16).await?;
        let done_17 = block(async {
            let new_19 = Val::tuple([
                {
                    let first_18 = fire_owner.clone();
                    if world.is_true(&first_18).await? {
                        first_18
                    } else {
                        Val::None
                    }
                },
                profile_home.clone(),
            ]);
            put_item(
                world,
                &world
                    .call(
                        &world.look_up("cron.scheduler:_running_fire_owners").await?,
                        "setdefault",
                        Args::new([fire_key.clone(), NewDict::default().done()]),
                    )
                    .await?,
                &execution_token.get(),
                new_19,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_16, done_17).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let done_20 = block(async {
            let scope_21 = call(
                world,
                "cron.scheduler:self_removal_delivery_scope",
                Args::new([item(world, &job.get(), &text("id")).await?]),
            )
            .await?;
            enter(world, &scope_21).await?;
            let done_22 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "cron.scheduler:_run_with_fire_claim_heartbeat",
                        Args::new([
                            job.get(),
                            world.closure(
                                "cron.scheduler:run_one_job.<locals>.<lambda>",
                                &[],
                                run_one_job_lambda,
                                vec![Param {
                                    name: "lost_ownership",
                                    kind: "",
                                    default: None,
                                }],
                                &[
                                    ("adapters", &adapters),
                                    ("cancel_event", &cancel_event),
                                    ("execution_token", &execution_token),
                                    ("extra_prompt", &extra_prompt),
                                    ("job", &job),
                                    ("loop", &loop_),
                                    ("verbose", &verbose),
                                ],
                            ),
                        ]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_21, done_22).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_23 = block(async {
            let scope_24 = world.look_up("cron.scheduler:_running_lock").await?;
            enter(world, &scope_24).await?;
            let done_25 = block(async {
                let executions = world
                    .call(
                        &world.look_up("cron.scheduler:_running_fire_owners").await?,
                        "get",
                        Args::new([fire_key.clone()]),
                    )
                    .await?;
                if !executions.is_none() {
                    world
                        .call(
                            &executions,
                            "pop",
                            Args::new([execution_token.get(), Val::None]),
                        )
                        .await?;
                    if !world.is_true(&executions).await? {
                        world
                            .call(
                                &world.look_up("cron.scheduler:_running_fire_owners").await?,
                                "pop",
                                Args::new([fire_key.clone(), Val::None]),
                            )
                            .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_24, done_25).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_23 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_20? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:run_one_job.<locals>.<lambda>`
fn run_one_job_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lost_ownership = locals.take("lost_ownership");
        let adapters = locals.shared("adapters");
        let cancel_event = locals.shared("cancel_event");
        let execution_token = locals.shared("execution_token");
        let extra_prompt = locals.shared("extra_prompt");
        let job = locals.shared("job");
        let loop_ = locals.shared("loop");
        let verbose = locals.shared("verbose");
        Ok(call(
            world,
            "cron.scheduler:_run_one_job_body",
            Args::new([job.get()])
                .with("adapters", adapters.get())
                .with("loop", loop_.get())
                .with("verbose", verbose.get())
                .with("extra_prompt", extra_prompt.get())
                .with("claim_lost", lost_ownership.clone())
                .with("transport_cancel", cancel_event.get())
                .with("execution_token", execution_token.get()),
        )
        .await?)
    })
}

/// `cron.scheduler:_record_fire_ownership_lost`
fn record_fire_ownership_lost(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let fire_owner = locals.take("fire_owner");
        let execution_id = locals.take("execution_id");
        let is_retry_run = world.look_up("cron.unreachable_retry:is_retry_run").await?;
        let job_id = item(world, &job, &text("id")).await?;
        if !fire_owner.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler:heartbeat_fire_claim",
                        Args::new([job_id.clone()]).with("expected_owner", fire_owner.clone()),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "cron.scheduler:mark_job_run",
                Args::new([
                    job_id.clone(),
                    Val::Bool(false),
                    world
                        .look_up("cron.scheduler:_OWNERSHIP_LOST_INTERRUPTED")
                        .await?,
                ])
                .with("expected_fire_owner", fire_owner.clone())
                .all_named(
                    &if world
                        .is_true(
                            &world
                                .call(&is_retry_run, "__call__", Args::new([job.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("ladder_rung"), Val::Bool(true));
                            new_1.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?,
            )
            .await?;
            call(
                world,
                "cron.scheduler:finish_execution",
                Args::new([execution_id.clone()])
                    .with("success", Val::Bool(false))
                    .with(
                        "error",
                        world
                            .look_up("cron.scheduler:_OWNERSHIP_LOST_INTERRUPTED")
                            .await?,
                    ),
            )
            .await?;
        } else {
            call(
                world,
                "cron.scheduler:record_discarded_result",
                Args::new([job.clone(), execution_id.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_compose_run_delivery`
fn compose_run_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let success = locals.take("success");
        let error = locals.take("error");
        let final_response = locals.take("final_response");
        let output_file = locals.take("output_file");
        let agent_declared = locals.take("agent_declared");
        let err = if world.is_true(&error).await? {
            call(world, "builtins:str", Args::new([error.clone()])).await?
        } else {
            text("")
        };
        let runtime_error = if world.is_true(&agent_declared).await? {
            text("")
        } else {
            err.clone()
        };
        let blocked_config_silent = world
            .call(
                &runtime_error,
                "startswith",
                Args::new([world
                    .look_up("cron.scheduler:BLOCKED_CONFIG_SILENT_MARKER")
                    .await?]),
            )
            .await?;
        let blocked_config = {
            let first_1 = blocked_config_silent.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &runtime_error,
                        "startswith",
                        Args::new([world
                            .look_up("cron.scheduler:BLOCKED_CONFIG_MARKER")
                            .await?]),
                    )
                    .await?
            }
        };
        let mut incident_acked = Val::Bool(false);
        let mut failure_incident_id = Val::None;
        let mut deliver_content = Val::None;
        if world.is_true(&blocked_config).await? && !world.is_true(&success).await? {
            let pf_text = world
                .call(
                    &call(
                        world,
                        "re:sub",
                        Args::new([
                            text("\\[blocked_config[^\\]]*\\]\\s*"),
                            text(""),
                            err.clone(),
                        ]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let blocked_config_notice = world
                .look_up("cron.scheduler_failure_copy:blocked_config_notice")
                .await?;
            deliver_content = world
                .call(
                    &blocked_config_notice,
                    "__call__",
                    Args::new([
                        {
                            let first_2 =
                                world.call(&job, "get", Args::new([text("name")])).await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                item(world, &job, &text("id")).await?
                            }
                        },
                        pf_text.clone(),
                    ]),
                )
                .await?;
        } else if world.is_true(&success).await? {
            deliver_content = final_response.clone();
            call(
                world,
                "cron.scheduler:_resolve_incidents_for_recovered_job",
                Args::new([job.clone()]),
            )
            .await?;
        } else {
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "cron.scheduler:_upsert_incident_for_failure",
                    Args::new([job.clone(), {
                        let first_3 = error.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }])
                    .with("output_file", output_file.clone())
                    .with(
                        "failure_type",
                        if world.is_true(&agent_declared).await? {
                            text("agent")
                        } else {
                            Val::None
                        },
                    ),
                )
                .await?,
            )
            .await?;
            incident_acked = part_4;
            failure_incident_id = part_5;
            if world.is_true(&incident_acked).await? {
                deliver_content = text("");
            } else if world.is_true(&agent_declared).await? {
                let generic_failure_notice = world
                    .look_up("cron.scheduler_failure_copy:generic_failure_notice")
                    .await?;
                deliver_content = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &generic_failure_notice,
                            "__call__",
                            Args::new([
                                {
                                    let first_6 =
                                        world.call(&job, "get", Args::new([text("name")])).await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        item(world, &job, &text("id")).await?
                                    }
                                },
                                item(world, &job, &text("id")).await?,
                                world
                                    .call(
                                        &world.call(&err, "strip", Args::default()).await?,
                                        "rstrip",
                                        Args::new([text(".")]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    &call(
                        world,
                        "cron.scheduler:_failure_streak_nudge",
                        Args::new([job.clone()]),
                    )
                    .await?,
                )
                .await?;
            } else {
                let hold_notice = world.look_up("cron.quota_hold:hold_notice").await?;
                deliver_content = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "cron.scheduler:_summarize_cron_failure_for_delivery",
                            Args::new([job.clone(), error.clone()]),
                        )
                        .await?,
                        &call(
                            world,
                            "cron.scheduler:_failure_streak_nudge",
                            Args::new([job.clone()]),
                        )
                        .await?,
                    )
                    .await?,
                    &world
                        .call(
                            &hold_notice,
                            "__call__",
                            Args::new([
                                job.clone(),
                                world
                                    .call(&job, "get", Args::new([text("_quota_hold_seconds")]))
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            }
        }
        Ok(Val::tuple([
            deliver_content.clone(),
            blocked_config.clone(),
            blocked_config_silent.clone(),
            incident_acked.clone(),
            failure_incident_id.clone(),
        ]))
    })
}

/// `cron.scheduler:_FireOwnership.__init__`
fn fire_ownership_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job = locals.take("job");
        let claim_lost = locals.take("claim_lost");
        let transport_cancel = locals.take("transport_cancel");
        let operator_cancel = locals.take("operator_cancel");
        world.set(&this, "job", job.clone()).await?;
        world.set(&this, "claim_lost", claim_lost.clone()).await?;
        world
            .set(&this, "transport_cancel", transport_cancel.clone())
            .await?;
        world
            .set(&this, "operator_cancel", operator_cancel.clone())
            .await?;
        world
            .set(
                &this,
                "cancel_event",
                if !claim_lost.is_none()
                    || !transport_cancel.is_none()
                    || !operator_cancel.is_none()
                {
                    call(
                        world,
                        "cron.scheduler:_CombinedCancelEvent",
                        Args::new([
                            claim_lost.clone(),
                            transport_cancel.clone(),
                            operator_cancel.clone(),
                        ]),
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        let claim = world
            .call(&job, "get", Args::new([text("fire_claim")]))
            .await?;
        world
            .set(
                &this,
                "owner",
                if world
                    .is_instance(&claim, &world.name("builtins:dict")?)
                    .await?
                {
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 =
                                world.call(&claim, "get", Args::new([text("by")])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_save_compose_deliver`
fn save_compose_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let fence = locals.take("fence");
        let final_response = locals.take("final_response");
        let output = locals.take("output");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let verbose = locals.take("verbose");
        let execution_token = locals.take("execution_token");
        let job = world.get(&d, "job").await?;
        let mut output_file = Val::None;
        let scope_1 = world
            .call(&fence, "side_effect_fence", Args::default())
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let owns_output = entered_3;
            if !world.is_true(&owns_output).await? {
                return Err(raised(
                    world,
                    &world
                        .look_up("cron.scheduler:_FireClaimLostDuringSideEffect")
                        .await?,
                )
                .await);
            }
            output_file = if world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler:self_removal_delivery_allowed",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                call(
                    world,
                    "cron.scheduler:save_job_output",
                    Args::new([item(world, &job, &text("id")).await?, output.clone()]),
                )
                .await?
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&verbose).await? && !output_file.is_none() {
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "info",
                    Args::new([text("Output saved to: %s"), output_file.clone()]),
                )
                .await?;
        }
        if world.is_true(&world.get(&d, "success").await?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler:_is_interrupted",
                        Args::new([
                            item(world, &job, &text("id")).await?,
                            execution_token.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            world.set(&d, "success", Val::Bool(false)).await?;
            world.set(&d, "error", text("Interrupted by gateway shutdown before the run finished (tool subprocess was killed mid-flight).")).await?;
        }
        let [part_4, part_5, part_6, part_7, part_8] = unpack(
            world,
            &call(
                world,
                "cron.scheduler:_compose_run_delivery",
                Args::new([job.clone()])
                    .with("success", world.get(&d, "success").await?)
                    .with("error", world.get(&d, "error").await?)
                    .with("final_response", final_response.clone())
                    .with("output_file", output_file.clone())
                    .with("agent_declared", world.get(&d, "agent_declared").await?),
            )
            .await?,
        )
        .await?;
        let deliver_content = part_4;
        world.set(&d, "blocked_config", part_5).await?;
        let silent_alert = part_6;
        world.set(&d, "incident_acked", part_7).await?;
        world.set(&d, "failure_incident_id", part_8).await?;
        world
            .set(&d, "should_deliver", {
                let first_9 = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&deliver_content, "strip", Args::default())
                        .await?]),
                )
                .await?;
                if world.is_true(&first_9).await? {
                    Val::Bool(!world.is_true(&silent_alert).await?)
                } else {
                    first_9
                }
            })
            .await?;
        if world
            .is_true(&world.get(&d, "should_deliver").await?)
            .await?
            && !(world.is_true(&world.get(&d, "success").await?).await?)
            && (world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("_model_unreachable")]))
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("_session_storage_busy")]))
                            .await?,
                    )
                    .await?)
        {
            let will_retry = world.look_up("cron.unreachable_retry:will_retry").await?;
            if world
                .is_true(
                    &world
                        .call(&will_retry, "__call__", Args::new([job.clone()]))
                        .await?,
                )
                .await?
            {
                world.set(&d, "should_deliver", Val::Bool(false)).await?;
                world
                    .call(
                        &world.look_up("cron.scheduler:logger").await?,
                        "info",
                        Args::new([
                            text("Job '%s': suppressing failure notice — automatic re-run pending"),
                            item(world, &job, &text("id")).await?,
                        ]),
                    )
                    .await?;
            }
        }
        if world
            .is_true(&world.get(&d, "should_deliver").await?)
            .await?
            && world.is_true(&world.get(&d, "success").await?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler:_is_cron_silence_response",
                        Args::new([deliver_content.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "info",
                    Args::new([
                        text("Job '%s': agent returned %s — skipping delivery"),
                        item(world, &job, &text("id")).await?,
                        world.look_up("cron.scheduler:SILENT_MARKER").await?,
                    ]),
                )
                .await?;
            world.set(&d, "should_deliver", Val::Bool(false)).await?;
        }
        if world
            .is_true(&world.get(&d, "should_deliver").await?)
            .await?
            && world
                .is_true(&world.call(&fence, "lost", Args::default()).await?)
                .await?
        {
            world.set(&d, "should_deliver", Val::Bool(false)).await?;
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "warning",
                    Args::new([
                        text("Job '%s': skipping delivery after fire claim ownership loss"),
                        item(world, &job, &text("id")).await?,
                    ]),
                )
                .await?;
        }
        if !(world
            .is_true(&world.get(&d, "should_deliver").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .set(
                &d,
                "unresolved_origin",
                call(
                    world,
                    "cron.scheduler:_origin_unresolved",
                    Args::new([job.clone()]).with(
                        "for_failure",
                        Val::Bool(!(world.is_true(&world.get(&d, "success").await?).await?)),
                    ),
                )
                .await?,
            )
            .await?;
        let execution_id = world
            .call(&job, "get", Args::new([text("execution_id")]))
            .await?;
        let mut owns_delivery = Val::None;
        if world.is_true(&execution_id).await?
            && !(world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("no_agent")]))
                        .await?,
                )
                .await?)
        {
            let enqueue = world.look_up("cron.delivery_queue:enqueue").await?;
            if world
                .is_true(&world.get(&d, "unresolved_origin").await?)
                .await?
                || (equal(
                    world,
                    &call(
                        world,
                        "cron.scheduler:_normalize_deliver_value",
                        Args::new([call(
                            world,
                            "cron.scheduler:_delivery_lane_value",
                            Args::new([job.clone()]).with(
                                "for_failure",
                                Val::Bool(
                                    !(world.is_true(&world.get(&d, "success").await?).await?),
                                ),
                            ),
                        )
                        .await?]),
                    )
                    .await?,
                    &text("local"),
                )
                .await?)
            {
                return Ok(Val::None);
            }
            let queued_job = call(world, "builtins:dict", Args::new([job.clone()])).await?;
            if world
                .is_true(&world.get(&d, "failure_incident_id").await?)
                .await?
            {
                put_item(
                    world,
                    &queued_job,
                    &text("_failure_incident_id"),
                    world.get(&d, "failure_incident_id").await?,
                )
                .await?;
            }
            let mut queued = Val::None;
            let scope_10 = world
                .call(&fence, "side_effect_fence", Args::default())
                .await?;
            let entered_12 = enter(world, &scope_10).await?;
            let done_11 = block(async {
                owns_delivery = entered_12;
                if !world.is_true(&owns_delivery).await? {
                    return Err(raised(
                        world,
                        &world
                            .look_up("cron.scheduler:_FireClaimLostDuringSideEffect")
                            .await?,
                    )
                    .await);
                }
                queued = world
                    .call(
                        &enqueue,
                        "__call__",
                        Args::new([
                            execution_id.clone(),
                            queued_job.clone(),
                            deliver_content.clone(),
                        ])
                        .with(
                            "for_failure",
                            Val::Bool(!(world.is_true(&world.get(&d, "success").await?).await?)),
                        ),
                    )
                    .await?;
                world.set(&d, "delivery_attempted", Val::Bool(true)).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_10, done_11).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            put_item(world, &job, &text("last_delivery_queued"), {
                let new_13 = NewDict::default();
                new_13.put(text("canonical"), {
                    let new_14 = NewDict::default();
                    new_14.put(text("status"), item(world, &queued, &text("status")).await?);
                    new_14.put(text("execution_id"), execution_id.clone());
                    new_14.done()
                });
                new_13.done()
            })
            .await?;
            return Ok(Val::None);
        }
        let mut done_15 = block(async {
            let scope_16 = world
                .call(&fence, "side_effect_fence", Args::default())
                .await?;
            let entered_18 = enter(world, &scope_16).await?;
            let done_17 = block(async {
                owns_delivery = entered_18;
                if !world.is_true(&owns_delivery).await? {
                    return Err(raised(
                        world,
                        &world
                            .look_up("cron.scheduler:_FireClaimLostDuringSideEffect")
                            .await?,
                    )
                    .await);
                }
                world.set(&d, "delivery_attempted", Val::Bool(true)).await?;
                world
                    .set(
                        &d,
                        "delivery_error",
                        call(
                            world,
                            "cron.scheduler:_deliver_result",
                            Args::new([job.clone(), deliver_content.clone()])
                                .with("adapters", adapters.clone())
                                .with("loop", loop_.clone())
                                .with(
                                    "for_failure",
                                    Val::Bool(
                                        !(world.is_true(&world.get(&d, "success").await?).await?),
                                    ),
                                ),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_16, done_17).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_15 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                let de = Val::from(error_19.clone());
                done_15 = block(async {
                    if world
                        .is_instance(
                            &de,
                            &world
                                .look_up("cron.scheduler:_FireClaimLostDuringSideEffect")
                                .await?,
                        )
                        .await?
                    {
                        return Err(error_19.clone());
                    }
                    world
                        .set(
                            &d,
                            "delivery_error",
                            call(world, "builtins:str", Args::new([de.clone()])).await?,
                        )
                        .await?;
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "error",
                            Args::new([
                                text("Delivery failed for job %s: %s"),
                                item(world, &job, &text("id")).await?,
                                de.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_15? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_deliver_crash_failure`
fn deliver_crash_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let err_text = locals.take("err_text");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let normalized_deliver = call(
            world,
            "cron.scheduler:_normalize_deliver_value",
            Args::new([call(
                world,
                "cron.scheduler:_delivery_lane_value",
                Args::new([job.clone()]).with("for_failure", Val::Bool(true)),
            )
            .await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "cron.scheduler:_upsert_incident_for_failure",
                Args::new([job.clone(), err_text.clone()]),
            )
            .await?,
        )
        .await?;
        let incident_acked = part_1;
        let failure_incident_id = part_2;
        if world.is_true(&incident_acked).await? {
            return Ok(Val::tuple([Val::None, text("suppressed_acked")]));
        }
        let mut delivery_error = Val::None;
        let mut done_3 = block(async {
            delivery_error = call(
                world,
                "cron.scheduler:_deliver_result",
                Args::new([
                    job.clone(),
                    op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "cron.scheduler:_summarize_cron_failure_for_delivery",
                            Args::new([job.clone(), err_text.clone()]),
                        )
                        .await?,
                        &call(
                            world,
                            "cron.scheduler:_failure_streak_nudge",
                            Args::new([job.clone()]),
                        )
                        .await?,
                    )
                    .await?,
                ])
                .with("adapters", adapters.clone())
                .with("loop", loop_.clone())
                .with("for_failure", Val::Bool(true)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let delivery_exc = Val::from(error_4.clone());
                done_3 = block(async {
                    delivery_error =
                        call(world, "builtins:str", Args::new([delivery_exc.clone()])).await?;
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "error",
                            Args::new([
                                text("Delivery failed for job %s: %s"),
                                item(world, &job, &text("id")).await?,
                                delivery_exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let unresolved_origin = {
            let first_5 = Val::Bool(!world.is_true(&delivery_error).await?);
            if world.is_true(&first_5).await? {
                call(
                    world,
                    "cron.scheduler:_origin_unresolved",
                    Args::new([job.clone()]).with("for_failure", Val::Bool(true)),
                )
                .await?
            } else {
                first_5
            }
        };
        let delivery_outcome = call(
            world,
            "cron.scheduler:_classify_delivery_outcome",
            Args::default()
                .with("delivery_error", delivery_error.clone())
                .with("should_deliver", Val::Bool(true))
                .with("unresolved_origin", unresolved_origin.clone())
                .with("normalized_deliver", normalized_deliver.clone())
                .with("incident_acked", Val::Bool(false))
                .with("success", Val::Bool(false))
                .with(
                    "delivery_queued",
                    world
                        .call(&job, "get", Args::new([text("last_delivery_queued")]))
                        .await?,
                )
                .with(
                    "notification_suppressed",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &job,
                                "get",
                                Args::new([text("_notification_all_targets_suppressed")]),
                            )
                            .await?]),
                    )
                    .await?,
                ),
        )
        .await?;
        if contains(
            world,
            &Val::tuple([text("delivered"), text("not_configured")]),
            &delivery_outcome,
        )
        .await?
        {
            call(
                world,
                "cron.scheduler:_mark_incident_alerted",
                Args::new([failure_incident_id.clone()]),
            )
            .await?;
        }
        Ok(Val::tuple([
            delivery_error.clone(),
            delivery_outcome.clone(),
        ]))
    })
}

/// `cron.scheduler:_apply_agent_failure_marker`
fn apply_agent_failure_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let success = locals.take("success");
        let error = locals.take("error");
        let final_response = locals.take("final_response");
        if world.is_true(&success).await?
            && !(world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("no_agent")]))
                        .await?,
                )
                .await?)
        {
            let marker_error = call(
                world,
                "cron.scheduler:_cron_failure_marker_error",
                Args::new([final_response.clone()]),
            )
            .await?;
            if !marker_error.is_none() {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    marker_error.clone(),
                    Val::Bool(true),
                ]));
            }
        }
        Ok(Val::tuple([
            success.clone(),
            error.clone(),
            Val::Bool(false),
        ]))
    })
}

/// `cron.scheduler:_run_one_job_body`
fn run_one_job_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let verbose = locals.take("verbose");
        let extra_prompt = locals.take("extra_prompt");
        let claim_lost = locals.take("claim_lost");
        let transport_cancel = locals.take("transport_cancel");
        let execution_token = locals.take("execution_token");
        let mut execution_id = world
            .call(&job.get(), "get", Args::new([text("execution_id")]))
            .await?;
        if !world.is_true(&execution_id).await? {
            execution_id = item(
                world,
                &call(
                    world,
                    "cron.scheduler:create_execution",
                    Args::new([item(world, &job.get(), &text("id")).await?])
                        .with("source", text("direct"))
                        .with(
                            "scheduled_instant",
                            world
                                .call(&job.get(), "get", Args::new([text("_scheduled_instant")]))
                                .await?,
                        ),
                )
                .await?,
                &text("id"),
            )
            .await?;
        }
        job.set(
            call(
                world,
                "builtins:dict",
                Args::new([job.get()]).with("execution_id", execution_id.clone()),
            )
            .await?,
        );
        let fence = call(
            world,
            "cron.scheduler:_FireOwnership",
            Args::new([
                job.get(),
                claim_lost.clone(),
                transport_cancel.clone(),
                call(
                    world,
                    "cron.scheduler:CancelRequest",
                    Args::new([execution_id.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let fire_owner = world.get(&fence, "owner").await?;
        let _side_effect_fence = world.get(&fence, "side_effect_fence").await?;
        let fire_claim_ownership_lost = world.get(&fence, "lost").await?;
        let mut delivery_attempted = Val::Bool(false);
        let mut delivery_error = Val::None;
        let mut fire_scope_tokens = Val::None;
        let mut terminal_scope_token = Val::None;
        let mut identity_token = Val::None;
        let mut done_1 = block(async {
fire_scope_tokens = call(world, "cron.scheduler:_install_fire_secret_scope", Args::default()).await?;
if !(world.is_true(&call(world, "cron.scheduler:claim_dispatch", Args::new([item(world, &job.get(), &text("id")).await?])).await?).await?) {
world.call(&world.look_up("cron.scheduler:logger").await?, "info", Args::new([text("Job '%s': one-shot dispatch limit reached — skipping"), world.call(&job.get(), "get", Args::new([text("name"), item(world, &job.get(), &text("id")).await?])).await?])).await?;
call(world, "cron.scheduler:finish_execution", Args::new([execution_id.clone()]).with("success", Val::Bool(false)).with("error", text("Dispatch claim rejected; execution was not started."))).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
identity_token = call(world, "cron.scheduler:_start_owned_run", Args::new([job.get(), execution_id.clone()])).await?;
if identity_token.is_none() {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Cron job %s lost execution ownership before start; skipping"), item(world, &job.get(), &text("id")).await?])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let install_profile_terminal_scope = world.look_up("terminal_backends.terminal_scope:install_profile_terminal_scope").await?;
terminal_scope_token = world.call(&install_profile_terminal_scope, "__call__", Args::new([call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?])).await?;
let deferred_agents = Shared::of(list(vec![]));
let teardown_deferred = world.closure("cron.scheduler:_run_one_job_body.<locals>._teardown_deferred", &[], run_one_job_body_teardown_deferred, vec![], &[("_deferred_agents", &deferred_agents), ("job", &job)]);
let run_kwargs = { let new_2 = NewDict::default();
new_2.put(text("defer_agent_teardown"), deferred_agents.get());
new_2.put(text("extra_prompt"), extra_prompt.clone());
new_2.put(text("execution_id"), execution_id.clone());
new_2.done() };
if !world.get(&fence, "cancel_event").await?.is_none() {
put_item(world, &run_kwargs, &text("cancel_event"), world.get(&fence, "cancel_event").await?).await?;
}
let outcome = call(world, "cron.scheduler:_run_job_unless_cancelled", Args::new([world.look_up("cron.scheduler:run_job").await?, job.get(), run_kwargs.clone(), teardown_deferred.clone(), fence.clone(), execution_id.clone(), fire_owner.clone()])).await?;
if outcome.is_none() {
return Ok(Flow::Return(Val::Bool(true)));
}
let [part_3, part_4, part_5, part_6] = unpack(world, &outcome).await?;
let mut success = part_3;
let output = part_4;
let final_response = part_5;
let mut error = part_6;
if world.is_true(&world.call(&fire_claim_ownership_lost, "__call__", Args::default()).await?).await? {
world.call(&teardown_deferred, "__call__", Args::default()).await?;
call(world, "cron.scheduler:_record_fire_ownership_lost", Args::new([job.get(), fire_owner.clone(), execution_id.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let [part_7, part_8, part_9] = unpack(world, &call(world, "cron.scheduler:_apply_agent_failure_marker", Args::new([job.get(), success.clone(), error.clone(), final_response.clone()])).await?).await?;
success = part_7;
error = part_8;
let agent_declared = part_9;
let d = call(world, "cron.scheduler:_RunDelivery", Args::default().with("job", job.get()).with("success", success.clone()).with("error", error.clone()).with("agent_declared", agent_declared.clone())).await?;
let mut done_10 = block(async {
call(world, "cron.scheduler:_save_compose_deliver", Args::new([d.clone(), fence.clone(), final_response.clone(), output.clone()]).with("adapters", adapters.clone()).with("loop", loop_.clone()).with("verbose", verbose.clone()).with("execution_token", execution_token.clone())).await?;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_10 {
let error_11 = error_11.clone();
if takes(world, &error_11, &world.look_up("cron.scheduler:_FireClaimLostDuringSideEffect").await?).await? {
done_10 = block(async {
world.set(&d, "side_effect_ownership_lost", Val::Bool(true)).await?;
Ok(Flow::Next)
}).await;
}
}
let end_12 = block(async {
let [part_13, part_14] = unpack(world, &Val::tuple([world.get(&d, "delivery_attempted").await?, world.get(&d, "delivery_error").await?])).await?;
delivery_attempted = part_13;
delivery_error = part_14;
world.call(&teardown_deferred, "__call__", Args::default()).await?;
Ok(Flow::Next)
}).await?;
match end_12 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_10? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if world.is_true(&world.get(&d, "side_effect_ownership_lost").await?).await? {
call(world, "cron.scheduler:_record_fire_ownership_lost", Args::new([job.get(), fire_owner.clone(), execution_id.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let fail_empty_response = world.look_up("cron.scheduler_bookkeeping:fail_empty_response").await?;
world.call(&fail_empty_response, "__call__", Args::new([d.clone(), final_response.clone()])).await?;
if world.is_true(&world.call(&fire_claim_ownership_lost, "__call__", Args::default()).await?).await? {
let transport_cancelled = world.call(&fence, "transport_cancelled", Args::default()).await?;
if world.is_true(&world.get(&d, "delivery_attempted").await?).await? && !(world.is_true(&world.get(&d, "delivery_error").await?).await?) && !world.is_true(&transport_cancelled).await? {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Job '%s': fire claim ownership lost after completed delivery; recording the delivered run's terminal status"), item(world, &job.get(), &text("id")).await?])).await?;
}
else {
if world.is_true(&transport_cancelled).await? {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Job '%s': transport cancellation arrived before terminal completion; recording the interrupted run"), item(world, &job.get(), &text("id")).await?])).await?;
}
call(world, "cron.scheduler:_record_fire_ownership_lost", Args::new([job.get(), fire_owner.clone(), execution_id.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
}
if world.is_true(&call(world, "cron.scheduler:_consume_interrupted_flag", Args::new([item(world, &job.get(), &text("id")).await?, execution_token.clone()])).await?).await? {
let finish_interrupted_run = world.look_up("cron.scheduler_bookkeeping:finish_interrupted_run").await?;
world.call(&finish_interrupted_run, "__call__", Args::new([job.get(), execution_id.clone(), delivery_error.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let finish_completed_run = world.look_up("cron.scheduler_bookkeeping:finish_completed_run").await?;
return Ok(Flow::Return(world.call(&finish_completed_run, "__call__", Args::new([d.clone(), fire_owner.clone(), execution_id.clone()]).with("adapters", adapters.clone()).with("loop", loop_.clone())).await?));
}).await;
        if let Err(error_15) = &done_1 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:BaseException")?).await? {
                let e = Val::from(error_15.clone());
                done_1 = block(async {
                    let cronexecutionunknown = world
                        .look_up("cron.scheduler_authority:CronExecutionUnknown")
                        .await?;
                    if world.is_instance(&e, &cronexecutionunknown).await? {
                        let give_up_execution =
                            world.look_up("cron.executions:give_up_execution").await?;
                        let sanitize_persisted_error = world
                            .look_up("cron.jobs_error_text:sanitize_persisted_error")
                            .await?;
                        let pause_for_unknown = world
                            .look_up("cron.scheduler_authority:pause_for_unknown")
                            .await?;
                        let reason = {
                            let first_16 = world
                                .call(
                                    &sanitize_persisted_error,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([e.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?;
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                text("unverified admission")
                            }
                        };
                        world
                            .call(
                                &pause_for_unknown,
                                "__call__",
                                Args::new([
                                    item(world, &job.get(), &text("id")).await?,
                                    execution_id.clone(),
                                    reason.clone(),
                                ]),
                            )
                            .await?;
                        world
                            .call(
                                &give_up_execution,
                                "__call__",
                                Args::new([execution_id.clone()]).with("reason", reason.clone()),
                            )
                            .await?;
                        world
                            .call(
                                &world.look_up("cron.scheduler:logger").await?,
                                "error",
                                Args::new([
                                    text("Cron %s paused with unverified admission: %s"),
                                    item(world, &job.get(), &text("id")).await?,
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let err_text = {
                        let first_17 = call(world, "builtins:str", Args::new([e.clone()])).await?;
                        if world.is_true(&first_17).await? {
                            first_17
                        } else {
                            world
                                .get(
                                    &call(world, "builtins:type", Args::new([e.clone()])).await?,
                                    "__name__",
                                )
                                .await?
                        }
                    };
                    let contained = Val::Bool(
                        world
                            .is_instance(
                                &e,
                                &Val::tuple([
                                    world.name("builtins:Exception")?,
                                    world
                                        .look_up("cron.scheduler:ConfigBackendUnavailable")
                                        .await?,
                                ]),
                            )
                            .await?,
                    );
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "error",
                            Args::new([
                                text("Error processing job %s: %s"),
                                item(world, &job.get(), &text("id")).await?,
                                err_text.clone(),
                            ])
                            .with(
                                "exc_info",
                                Val::tuple([
                                    call(world, "builtins:type", Args::new([e.clone()])).await?,
                                    e.clone(),
                                    world.get(&e, "__traceback__").await?,
                                ]),
                            ),
                        )
                        .await?;
                    let mut delivery_outcome = text("suppressed");
                    if world.is_true(&contained).await?
                        && !world.is_true(&delivery_attempted).await?
                        && !(world
                            .is_instance(
                                &e,
                                &world
                                    .look_up("cron.scheduler:_FireClaimLostDuringSideEffect")
                                    .await?,
                            )
                            .await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(&fire_claim_ownership_lost, "__call__", Args::default())
                                    .await?,
                            )
                            .await?)
                    {
                        let [part_18, part_19] = unpack(
                            world,
                            &call(
                                world,
                                "cron.scheduler:_deliver_crash_failure",
                                Args::new([job.get(), err_text.clone()])
                                    .with("adapters", adapters.clone())
                                    .with("loop", loop_.clone()),
                            )
                            .await?,
                        )
                        .await?;
                        delivery_error = part_18;
                        delivery_outcome = part_19;
                    }
                    let mut record_err = Val::None;
                    let mut done_20 = block(async {
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "cron.scheduler:_consume_interrupted_flag",
                                    Args::new([
                                        item(world, &job.get(), &text("id")).await?,
                                        execution_token.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
                            && !(world
                                .is_true(
                                    &call(
                                        world,
                                        "cron.scheduler:self_removal_delivery_allowed",
                                        Args::new([item(world, &job.get(), &text("id")).await?]),
                                    )
                                    .await?,
                                )
                                .await?)
                        {
                            let mark_kwargs = NewDict::default().done();
                            if !fire_owner.is_none() {
                                put_item(
                                    world,
                                    &mark_kwargs,
                                    &text("expected_fire_owner"),
                                    fire_owner.clone(),
                                )
                                .await?;
                            }
                            if world.is_true(&contained).await? {
                                put_item(
                                    world,
                                    &mark_kwargs,
                                    &text("delivery_error"),
                                    delivery_error.clone(),
                                )
                                .await?;
                            }
                            let is_retry_run =
                                world.look_up("cron.unreachable_retry:is_retry_run").await?;
                            if world
                                .is_true(
                                    &world
                                        .call(&is_retry_run, "__call__", Args::new([job.get()]))
                                        .await?,
                                )
                                .await?
                            {
                                put_item(
                                    world,
                                    &mark_kwargs,
                                    &text("ladder_rung"),
                                    Val::Bool(true),
                                )
                                .await?;
                            }
                            call(
                                world,
                                "cron.scheduler:mark_job_run",
                                Args::new([
                                    item(world, &job.get(), &text("id")).await?,
                                    Val::Bool(false),
                                    err_text.clone(),
                                ])
                                .all_named(&mark_kwargs, world)
                                .await?,
                            )
                            .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_21) = &done_20 {
                        let error_21 = error_21.clone();
                        if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                            record_err = Val::from(error_21.clone());
                            done_20 = block(async {
                                world
                                    .call(
                                        &world.look_up("cron.scheduler:logger").await?,
                                        "error",
                                        Args::new([
                                            text("Failed to record interrupted run for job %s: %s"),
                                            item(world, &job.get(), &text("id")).await?,
                                            record_err.clone(),
                                        ]),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_20? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    let mut done_22 = block(async {
                        call(
                            world,
                            "cron.scheduler:finish_execution",
                            Args::new([execution_id.clone()])
                                .with("success", Val::Bool(false))
                                .with("error", err_text.clone())
                                .with("delivery_outcome", delivery_outcome.clone()),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_23) = &done_22 {
                        let error_23 = error_23.clone();
                        if takes(world, &error_23, &world.name("builtins:Exception")?).await? {
                            record_err = Val::from(error_23.clone());
                            done_22 = block(async {
                                world
                                    .call(
                                        &world.look_up("cron.scheduler:logger").await?,
                                        "error",
                                        Args::new([
                                            text(
                                                "Failed to finish execution record for job %s: %s",
                                            ),
                                            item(world, &job.get(), &text("id")).await?,
                                            record_err.clone(),
                                        ]),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_22? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    if !world.is_true(&contained).await? {
                        return Err(error_15.clone());
                    }
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_24 = block(async {
            call(
                world,
                "cron.scheduler:clear_cancel",
                Args::new([execution_id.clone()]),
            )
            .await?;
            call(
                world,
                "cron.scheduler:exit_cron_execution",
                Args::new([identity_token.clone()]),
            )
            .await?;
            if !fire_scope_tokens.is_none() {
                call(
                    world,
                    "cron.scheduler:_reset_fire_secret_scope",
                    Args::new([fire_scope_tokens.clone()]),
                )
                .await?;
            }
            if !terminal_scope_token.is_none() {
                let reset_terminal_scope = world
                    .look_up("terminal_backends.terminal_scope:reset_terminal_scope")
                    .await?;
                world
                    .call(
                        &reset_terminal_scope,
                        "__call__",
                        Args::new([terminal_scope_token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_24 {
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

/// `cron.scheduler:_run_one_job_body.<locals>._teardown_deferred`
fn run_one_job_body_teardown_deferred(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deferred_agents = locals.shared("_deferred_agents");
        let job = locals.shared("job");
        let mut each_1 = Each::of(world, &deferred_agents.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let deferred_agent = thing_2;
            call(
                world,
                "cron.scheduler:_teardown_cron_agent",
                Args::new([
                    deferred_agent.clone(),
                    item(world, &job.get(), &text("id")).await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_worktree_maintenance_repos`
fn worktree_maintenance_repos(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repos = call(world, "builtins:set", Args::default()).await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let registered_repos = world
                .look_up("hermes_cli.worktree_registry:registered_repos")
                .await?;
            world
                .call(
                    &repos,
                    "update",
                    Args::new([world
                        .call(&registered_repos, "__call__", Args::default())
                        .await?]),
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
        let scope_3 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let install_root = call(
                world,
                "cron.scheduler:Path",
                Args::new([call(world, "cron.scheduler:project_root_str", Args::default()).await?]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &install_root, &text(".git")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &repos,
                        "add",
                        Args::new([
                            call(world, "builtins:str", Args::new([install_root.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
            let resolve_usable_git = world
                .look_up("hermes_platform.resolver.git:resolve_usable_git")
                .await?;
            let mut git = Val::None;
            let mut probe = Val::None;
            let mut each_7 = Each::of(
                world,
                &if world
                    .is_true(&{
                        git = world
                            .call(&resolve_usable_git, "__call__", Args::default())
                            .await?;
                        git.clone()
                    })
                    .await?
                {
                    world.call(&load_jobs, "__call__", Args::default()).await?
                } else {
                    Val::tuple([])
                },
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let job = thing_8;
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
                if !world.is_true(&workdir).await?
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "cron.scheduler:Path",
                                        Args::new([workdir.clone()]),
                                    )
                                    .await?,
                                    "is_dir",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                let mut done_10 = block(async {
                    probe = call(
                        world,
                        "subprocess:run",
                        Args::new([list(vec![
                            git.clone(),
                            text("-C"),
                            workdir.clone(),
                            text("rev-parse"),
                            text("--show-toplevel"),
                        ])])
                        .with("capture_output", Val::Bool(true))
                        .with("text", Val::Bool(true))
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace"))
                        .with("timeout", Val::Int(5))
                        .with("check", Val::Bool(false)),
                    )
                    .await?;
                    if (equal(world, &world.get(&probe, "returncode").await?, &Val::Int(0)).await?)
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &world.get(&probe, "stdout").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        world
                            .call(
                                &repos,
                                "add",
                                Args::new([world
                                    .call(
                                        &world.get(&probe, "stdout").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_11) = &done_10 {
                    let error_11 = error_11.clone();
                    if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                        done_10 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_10? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([repos.clone()])).await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let r = thing_14;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &call(world, "cron.scheduler:Path", Args::new([r.clone()]))
                                        .await?,
                                    &text(".worktrees"),
                                )
                                .await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_12.push(r.clone());
            }
            all_12
        }))
    })
}

/// `cron.scheduler:_maybe_reap_dead_owners`
fn maybe_reap_dead_owners(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reap_key = call(
            world,
            "cron.scheduler:hermes_home_key",
            Args::new([call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?]),
        )
        .await?;
        let reap_now = call(world, "time:monotonic", Args::default()).await?;
        let last_reap = world
            .call(
                &world
                    .look_up("cron.scheduler:_last_dead_owner_reap_at")
                    .await?,
                "get",
                Args::new([reap_key.clone()]),
            )
            .await?;
        if !last_reap.is_none()
            && (ordered(
                world,
                &op(world, Op::Sub, &reap_now, &last_reap).await?,
                &world
                    .look_up("cron.scheduler:_DEAD_OWNER_REAP_INTERVAL_SECONDS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let new_1 = reap_now.clone();
        put_item(
            world,
            &world
                .look_up("cron.scheduler:_last_dead_owner_reap_at")
                .await?,
            &reap_key,
            new_1,
        )
        .await?;
        let mut done_2 = block(async {
let recover_interrupted_executions = world.look_up("cron.executions:recover_interrupted_executions").await?;
let reclaimed = world.call(&recover_interrupted_executions, "__call__", Args::default()).await?;
if world.is_true(&reclaimed).await? {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Reclaimed %d cron execution(s) whose owner process died before reaching a terminal state (marked unknown)"), reclaimed.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let reap_exc = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([
                                text("Dead-owner execution reclaim failed: %s"),
                                reap_exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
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

/// `cron.scheduler:_process_due_job`
fn process_due_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let verbose = locals.take("verbose");
        let mut claimed = Val::None;
        let mut done_1 = block(async {
            claimed = call(
                world,
                "cron.scheduler:claim_job_for_fire",
                Args::new([item(world, &job, &text("id")).await?])
                    .with("return_job", Val::Bool(true)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:store_health").await?,
                            "note_unwritable",
                            Args::new([
                                exc.clone(),
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("skipped job '");
                                    shown_3 += &shown(
                                        world,
                                        &{
                                            let first_4 = world
                                                .call(&job, "get", Args::new([text("name")]))
                                                .await?;
                                            if world.is_true(&first_4).await? {
                                                first_4
                                            } else {
                                                item(world, &job, &text("id")).await?
                                            }
                                        },
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_3.push_str("'");
                                    Val::from(shown_3)
                                },
                                text("claim"),
                                list(vec![job.clone()]),
                            ]),
                        )
                        .await?;
                    call(
                        world,
                        "cron.scheduler:settle_unstarted_execution",
                        Args::new([
                            item(world, &job, &text("execution_id")).await?,
                            item(world, &job, &text("id")).await?,
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("Cron store unwritable; not started: ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            },
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "cron.scheduler:settle_unstarted_execution",
                        Args::new([
                            item(world, &job, &text("execution_id")).await?,
                            item(world, &job, &text("id")).await?,
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("Fire claim failed: ");
                                shown_6 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(world, "builtins:type", Args::new([exc.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_6.push_str(": ");
                                shown_6 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_6)
                            },
                        ]),
                    )
                    .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&claimed).await? {
            call(
                world,
                "cron.scheduler:finish_execution",
                Args::new([item(world, &job, &text("execution_id")).await?])
                    .with("success", Val::Bool(false))
                    .with("error", text("Fire claim lost; execution was not started.")),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let claimed_job = if world
            .is_instance(&claimed, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "builtins:dict", Args::new([claimed.clone()])).await?
        } else {
            call(world, "builtins:dict", Args::new([job.clone()])).await?
        };
        put_item(
            world,
            &claimed_job,
            &text("execution_id"),
            item(world, &job, &text("execution_id")).await?,
        )
        .await?;
        put_item(
            world,
            &claimed_job,
            &text("_scheduled_instant"),
            world
                .call(&job, "get", Args::new([text("_scheduled_instant")]))
                .await?,
        )
        .await?;
        call(
            world,
            "cron.scheduler:run_one_job",
            Args::new([claimed_job.clone()])
                .with("adapters", adapters.clone())
                .with("loop", loop_.clone())
                .with("verbose", verbose.clone()),
        )
        .await
    })
}

/// `cron.scheduler:_submit_with_guard`
fn submit_with_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let pool = locals.take("pool");
        let process_job = locals.shared("process_job");
        let job_id = Shared::of(item(world, &job.get(), &text("id")).await?);
        let job_label = Shared::of(
            world
                .call(&job.get(), "get", Args::new([text("name"), job_id.get()]))
                .await?,
        );
        let clear_run_claim_best_effort = world.closure(
            "cron.scheduler:_submit_with_guard.<locals>._clear_run_claim_best_effort",
            &[],
            submit_with_guard_clear_run_claim_best_effort,
            vec![],
            &[
                ("job", &job),
                ("job_id", &job_id),
                ("job_label", &job_label),
            ],
        );
        let not_dispatched_shutdown = world.closure(
            "cron.scheduler:_submit_with_guard.<locals>._not_dispatched_shutdown",
            &[],
            submit_with_guard_not_dispatched_shutdown,
            vec![],
            &[("job_label", &job_label)],
        );
        if world
            .is_true(
                &call(
                    world,
                    "cron.scheduler:_interpreter_shutting_down",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&not_dispatched_shutdown, "__call__", Args::default())
                .await?;
            world
                .call(&clear_run_claim_best_effort, "__call__", Args::default())
                .await?;
            return Ok(Val::None);
        }
        let registration_owner = Shared::of(call(world, "builtins:object", Args::default()).await?);
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.scheduler:try_register_running_job",
                    Args::new([job_id.get()]).with("owner", registration_owner.get()),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "info",
                    Args::new([text("Job '%s' already running — skipping"), job_label.get()]),
                )
                .await?;
            return Ok(Val::None);
        }
        let claim_home = call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?;
        let mut execution = Val::None;
        let mut dispatched_job = Val::None;
        let mut ctx = Val::None;
        let mut done_1 = block(async {
            execution = call(
                world,
                "cron.scheduler:create_execution",
                Args::new([job_id.get()])
                    .with("source", text("builtin"))
                    .with(
                        "scheduled_instant",
                        world
                            .call(&job.get(), "get", Args::new([text("_scheduled_instant")]))
                            .await?,
                    ),
            )
            .await?;
            dispatched_job = call(
                world,
                "builtins:dict",
                Args::new([job.get()])
                    .with("execution_id", item(world, &execution, &text("id")).await?),
            )
            .await?;
            call(
                world,
                "cron.scheduler:note_cron_execution",
                Args::new([dispatched_job.clone()]),
            )
            .await?;
            ctx = call(world, "contextvars:copy_context", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let execution_err = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "cron.scheduler:release_running_job",
                        Args::new([job_id.get()])
                            .with("home", claim_home.clone())
                            .with("owner", registration_owner.get()),
                    )
                    .await?;
                    world
                        .call(&clear_run_claim_best_effort, "__call__", Args::default())
                        .await?;
                    if !execution.is_none() {
                        call(
                            world,
                            "cron.scheduler:settle_unstarted_execution",
                            Args::new([
                                item(world, &execution, &text("id")).await?,
                                job_id.get(),
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("Dispatch preparation failed: ");
                                    shown_3 += &shown(
                                        world,
                                        &world
                                            .get(
                                                &call(
                                                    world,
                                                    "builtins:type",
                                                    Args::new([execution_err.clone()]),
                                                )
                                                .await?,
                                                "__name__",
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_3.push_str(": ");
                                    shown_3 += &shown(world, &execution_err, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                            ]),
                        )
                        .await?;
                    }
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "exception",
                            Args::new([
                                text("Job '%s' not dispatched: %s failed: %s"),
                                job_label.get(),
                                if execution.is_none() {
                                    text("execution creation")
                                } else {
                                    text("dispatch preparation")
                                },
                                execution_err.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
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
        let run_and_release = world.closure(
            "cron.scheduler:_submit_with_guard.<locals>._run_and_release",
            &[],
            submit_with_guard_run_and_release,
            vec![
                Param {
                    name: "j",
                    kind: "",
                    default: Some(dispatched_job.clone()),
                },
                Param {
                    name: "ctx",
                    kind: "",
                    default: Some(ctx.clone()),
                },
                Param {
                    name: "home",
                    kind: "",
                    default: Some(claim_home.clone()),
                },
            ],
            &[
                ("process_job", &process_job),
                ("registration_owner", &registration_owner),
            ],
        );
        let mut fut = Val::None;
        let mut done_4 = block(async {
            fut = world
                .call(&pool, "submit", Args::new([run_and_release.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let submit_err = Val::from(error_5.clone());
                done_4 = block(async {
                    call(
                        world,
                        "cron.scheduler:release_running_job",
                        Args::new([job_id.get()])
                            .with("home", claim_home.clone())
                            .with("owner", registration_owner.get()),
                    )
                    .await?;
                    world
                        .call(&clear_run_claim_best_effort, "__call__", Args::default())
                        .await?;
                    call(
                        world,
                        "cron.scheduler:finish_execution",
                        Args::new([item(world, &execution, &text("id")).await?])
                            .with("success", Val::Bool(false))
                            .with("error", {
                                let mut shown_6 = String::new();
                                shown_6.push_str("Executor dispatch failed: ");
                                shown_6 += &shown(world, &submit_err, ' ', "").await?;
                                Val::from(shown_6)
                            }),
                    )
                    .await?;
                    if world
                        .is_instance(&submit_err, &world.name("builtins:RuntimeError")?)
                        .await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "cron.scheduler:_interpreter_shutting_down",
                                    Args::new([submit_err.clone()]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        world
                            .call(&not_dispatched_shutdown, "__call__", Args::default())
                            .await?;
                    } else {
                        world
                            .call(
                                &world.look_up("cron.scheduler:logger").await?,
                                "error",
                                Args::new([
                                    text("Job '%s' not dispatched: %s"),
                                    job_label.get(),
                                    submit_err.clone(),
                                ]),
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_7 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let submit_key = call(
                world,
                "cron.scheduler:_inflight_key",
                Args::new([job_id.get(), claim_home.clone()]),
            )
            .await?;
            if is_same(
                &world
                    .call(
                        &world
                            .look_up("cron.scheduler:_running_registration_owners")
                            .await?,
                        "get",
                        Args::new([submit_key.clone()]),
                    )
                    .await?,
                &registration_owner.get(),
            ) {
                let new_9 = fut.clone();
                put_item(
                    world,
                    &world.look_up("cron.scheduler:_running_futures").await?,
                    &submit_key,
                    new_9,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(fut.clone())
    })
}

/// `cron.scheduler:_submit_with_guard.<locals>._clear_run_claim_best_effort`
fn submit_with_guard_clear_run_claim_best_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let job_id = locals.shared("job_id");
        let job_label = locals.shared("job_label");
        let schedule = world
            .call(&job.get(), "get", Args::new([text("schedule")]))
            .await?;
        if !(world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world
                    .call(&schedule, "get", Args::new([text("kind")]))
                    .await?,
                &text("once"),
            )
            .await?))
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "cron.scheduler:clear_run_claim",
                Args::new([job_id.get()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let claim_err = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("Could not clear run_claim for job '%s' after dispatch failure: %s (claim will expire at TTL)"), job_label.get(), claim_err.clone()])).await?;
Ok(Flow::Next)
}).await;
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

/// `cron.scheduler:_submit_with_guard.<locals>._not_dispatched_shutdown`
fn submit_with_guard_not_dispatched_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_label = locals.shared("job_label");
        world
            .call(
                &world.look_up("cron.scheduler:logger").await?,
                "warning",
                Args::new([
                    text("Job '%s' not dispatched — interpreter is shutting down"),
                    job_label.get(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_submit_with_guard.<locals>._run_and_release`
fn submit_with_guard_run_and_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let j = locals.take("j");
        let ctx = locals.take("ctx");
        let home = locals.take("home");
        let process_job = locals.shared("process_job");
        let registration_owner = locals.shared("registration_owner");
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&ctx, "run", Args::new([process_job.get(), j.clone()]))
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "cron.scheduler:release_running_job",
                Args::new([item(world, &j, &text("id")).await?])
                    .with("home", home.clone())
                    .with("owner", registration_owner.get()),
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

pub(super) static NAMES: Names = &[
    code!("cron.scheduler:_failure_streak_nudge", failure_streak_nudge),
    code!(
        "cron.scheduler:_summarize_cron_failure_for_delivery",
        summarize_cron_failure_for_delivery
    ),
    code!(
        "cron.scheduler:_repeat_alert_withheld",
        repeat_alert_withheld
    ),
    code!("cron.scheduler:get_running_job_ids", get_running_job_ids),
    code!(
        "cron.scheduler:get_running_job_details",
        get_running_job_details
    ),
    code!("cron.scheduler:get_wedged_job_ids", get_wedged_job_ids),
    code!("cron.scheduler:_wedged_inflight_keys", wedged_inflight_keys),
    code!(
        "cron.scheduler:get_restart_wait_cron_counts",
        get_restart_wait_cron_counts
    ),
    code!("cron.scheduler:is_job_running", is_job_running),
    code!(
        "cron.scheduler:_note_restart_safe_waiter",
        note_restart_safe_waiter
    ),
    code!(
        "cron.scheduler:_record_external_cron_worker",
        record_external_cron_worker
    ),
    code!(
        "cron.scheduler:try_register_running_job",
        try_register_running_job
    ),
    code!("cron.scheduler:release_running_job", release_running_job),
    code!(
        "cron.scheduler:_cron_interval_minutes",
        cron_interval_minutes
    ),
    code!("cron.scheduler:_job_interval_minutes", job_interval_minutes),
    code!(
        "cron.scheduler:get_inflight_guard_stats",
        get_inflight_guard_stats
    ),
    code!("cron.scheduler:sweep_stale_inflight", sweep_stale_inflight),
    code!(
        "cron.scheduler:mark_running_jobs_interrupted",
        mark_running_jobs_interrupted
    ),
    code!("cron.scheduler:_is_interrupted", is_interrupted),
    code!(
        "cron.scheduler:_consume_interrupted_flag",
        consume_interrupted_flag
    ),
    code!("cron.scheduler:_get_hermes_home", get_hermes_home),
    code!("cron.scheduler:_is_fd_exhaustion", is_fd_exhaustion),
    code!("cron.scheduler:drain_delivery_queue", drain_delivery_queue),
    code!(
        "cron.scheduler:_run_with_fire_claim_heartbeat",
        run_with_fire_claim_heartbeat
    ),
    code!("cron.scheduler:run_one_job", run_one_job),
    code!(
        "cron.scheduler:_record_fire_ownership_lost",
        record_fire_ownership_lost
    ),
    code!("cron.scheduler:_compose_run_delivery", compose_run_delivery),
    code!(
        "cron.scheduler:_FireOwnership.__init__",
        fire_ownership_init
    ),
    code!("cron.scheduler:_save_compose_deliver", save_compose_deliver),
    code!(
        "cron.scheduler:_deliver_crash_failure",
        deliver_crash_failure
    ),
    code!(
        "cron.scheduler:_apply_agent_failure_marker",
        apply_agent_failure_marker
    ),
    code!("cron.scheduler:_run_one_job_body", run_one_job_body),
    code!(
        "cron.scheduler:_worktree_maintenance_repos",
        worktree_maintenance_repos
    ),
    code!(
        "cron.scheduler:_maybe_reap_dead_owners",
        maybe_reap_dead_owners
    ),
    code!("cron.scheduler:_process_due_job", process_due_job),
    code!("cron.scheduler:_submit_with_guard", submit_with_guard),
];
