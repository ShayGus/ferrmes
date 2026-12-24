//! `cron.scheduler_provider` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_provider:_note_tick_failure`
fn note_tick_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let consecutive_failures = locals.take("consecutive_failures");
        let is_fd_exhaustion = world.look_up("cron.scheduler:_is_fd_exhaustion").await?;
        let reclaim_fds_best_effort = world
            .look_up("cron.scheduler:_reclaim_fds_best_effort")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_fd_exhaustion, "__call__", Args::new([exc.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(&reclaim_fds_best_effort, "__call__", Args::default())
                .await?;
            return op(world, Op::Add, &consecutive_failures, &Val::Int(1)).await;
        }
        Ok(Val::Int(0))
    })
}

/// `cron.scheduler_provider:_existing_profile_homes`
fn existing_profile_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut profile_homes = locals.take("profile_homes");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([profile_homes.clone()]),
                )
                .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                profile_homes = call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(&profile_homes, "__call__", Args::default())
                        .await?]),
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
                                &world.look_up("cron.scheduler_provider:logger").await?,
                                "warning",
                                Args::new([text(
                                    "cron profile enumeration failed; skipping this cycle",
                                )])
                                .with("exc_info", error_2.clone()),
                            )
                            .await?;
                        return Ok(Flow::Return(list(vec![])));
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
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &profile_homes).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let entry = thing_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "cron.scheduler_provider:Path",
                                    Args::new([item(
                                        world,
                                        &call(
                                            world,
                                            "cron.scheduler_provider:_profile_entry",
                                            Args::new([entry.clone()]),
                                        )
                                        .await?,
                                        &Val::Int(1),
                                    )
                                    .await?]),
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
                all_3.push(entry.clone());
            }
            all_3
        }))
    })
}

/// `cron.scheduler_provider:CronScheduler.claim_fire`
fn cron_scheduler_claim_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        let force = locals.take("force");
        let manual = locals.take("manual");
        let occurrence = locals.take("occurrence");
        let create_execution = world.look_up("cron.executions:create_execution").await?;
        let finish_execution = world.look_up("cron.executions:finish_execution").await?;
        let set_execution_occurrence = world
            .look_up("cron.executions:set_execution_occurrence")
            .await?;
        let claim_job_for_fire = world.look_up("cron.jobs:claim_job_for_fire").await?;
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
            return Ok(Val::None);
        }
        let execution = world
            .call(
                &create_execution,
                "__call__",
                Args::new([job_id.clone()]).with("source", world.get(&this, "name").await?),
            )
            .await?;
        let claim_kwargs = {
            let new_1 = NewDict::default();
            new_1.put(text("return_job"), Val::Bool(true));
            new_1.done()
        };
        if world.is_true(&force).await? {
            put_item(world, &claim_kwargs, &text("force"), Val::Bool(true)).await?;
        }
        if world.is_true(&manual).await? {
            put_item(world, &claim_kwargs, &text("manual"), Val::Bool(true)).await?;
        }
        if world.is_true(&occurrence).await? {
            put_item(
                world,
                &claim_kwargs,
                &text("occurrence"),
                occurrence.clone(),
            )
            .await?;
        }
        let mut claimed_job = Val::None;
        let mut done_2 = block(async {
            claimed_job = world
                .call(
                    &claim_job_for_fire,
                    "__call__",
                    Args::new([job_id.clone()])
                        .all_named(&claim_kwargs, world)
                        .await?,
                )
                .await?;
            if world
                .is_instance(&claimed_job, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &set_execution_occurrence,
                        "__call__",
                        Args::new([
                            item(world, &execution, &text("id")).await?,
                            world
                                .call(&claimed_job, "get", Args::new([text("_scheduled_instant")]))
                                .await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &finish_execution,
                            "__call__",
                            Args::new([item(world, &execution, &text("id")).await?])
                                .with("success", Val::Bool(false))
                                .with("error", {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("Fire claim failed before dispatch: ");
                                    shown_4 += &shown(
                                        world,
                                        &world
                                            .get(
                                                &call(
                                                    world,
                                                    "builtins:type",
                                                    Args::new([exc.clone()]),
                                                )
                                                .await?,
                                                "__name__",
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str(": ");
                                    shown_4 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_4)
                                }),
                        )
                        .await?;
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&claimed_job, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &finish_execution,
                    "__call__",
                    Args::new([item(world, &execution, &text("id")).await?])
                        .with("success", Val::Bool(false))
                        .with("error", text("Fire claim was not acquired")),
                )
                .await?;
            return Ok(Val::None);
        }
        put_item(
            world,
            &claimed_job,
            &text("execution_id"),
            item(world, &execution, &text("id")).await?,
        )
        .await?;
        Ok(claimed_job.clone())
    })
}

/// `cron.scheduler_provider:CronScheduler.fire_claimed`
fn cron_scheduler_fire_claimed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed_job = locals.take("claimed_job");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let cancel_event = locals.take("cancel_event");
        let run_one_job = world.look_up("cron.scheduler:run_one_job").await?;
        world
            .call(
                &run_one_job,
                "__call__",
                Args::new([claimed_job.clone()])
                    .with("adapters", adapters.clone())
                    .with("loop", loop_.clone())
                    .with("cancel_event", cancel_event.clone()),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.scheduler_provider:profile_delivery_adapters`
fn profile_delivery_adapters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.shared("profile_name");
        let adapters = locals.take("adapters");
        let default_profile = locals.take("default_profile");
        let profile_adapters = locals.shared("profile_adapters");
        let profile_bot_platforms = locals.shared("profile_bot_platforms");
        let cron_delivery_adapters = world
            .look_up("cron.scheduler_preflight:cron_delivery_adapters")
            .await?;
        if profile_name.get().is_none()
            || (equal(world, &profile_name.get(), &default_profile).await?)
        {
            return Ok(adapters.clone());
        }
        let mut own = Val::None;
        if profile_adapters.get().is_none() {
            own = NewDict::default().done();
        } else {
            own = world.closure(
                "cron.scheduler_provider:profile_delivery_adapters.<locals>.own",
                &[],
                profile_delivery_adapters_own,
                vec![],
                &[
                    ("profile_adapters", &profile_adapters),
                    ("profile_name", &profile_name),
                ],
            );
        }
        let mut owned = Val::None;
        if profile_bot_platforms.get().is_none() {
            owned = Val::None;
        } else {
            owned = world.closure(
                "cron.scheduler_provider:profile_delivery_adapters.<locals>.owned",
                &[],
                profile_delivery_adapters_owned,
                vec![],
                &[
                    ("profile_bot_platforms", &profile_bot_platforms),
                    ("profile_name", &profile_name),
                ],
            );
        }
        world
            .call(
                &cron_delivery_adapters,
                "__call__",
                Args::new([own.clone(), owned.clone(), adapters.clone()]),
            )
            .await
    })
}

/// `cron.scheduler_provider:profile_delivery_adapters.<locals>.own`
fn profile_delivery_adapters_own(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_adapters = locals.shared("profile_adapters");
        let profile_name = locals.shared("profile_name");
        world
            .call(
                &profile_adapters.get(),
                "get",
                Args::new([profile_name.get()]),
            )
            .await
    })
}

/// `cron.scheduler_provider:profile_delivery_adapters.<locals>.owned`
fn profile_delivery_adapters_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_bot_platforms = locals.shared("profile_bot_platforms");
        let profile_name = locals.shared("profile_name");
        world
            .call(
                &profile_bot_platforms.get(),
                "get",
                Args::new([profile_name.get()]),
            )
            .await
    })
}

/// `cron.scheduler_provider:fire_overdue_jobs`
fn fire_overdue_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let mut now = locals.take("now");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:ImportError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let estop_check_paused = world.look_up("agent.estop:check_paused").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &estop_check_paused,
                            "__call__",
                            Args::new([
                                text("cron-misfire"),
                                world.look_up("cron.scheduler_provider:logger").await?,
                            ]),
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let datetime = world.look_up("datetime:datetime").await?;
        if world
            .is_instance(
                &provider,
                &world
                    .look_up("cron.scheduler_provider:InProcessCronScheduler")
                    .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        let grace_minutes = call(
            world,
            "cron.scheduler_provider:_misfire_grace_minutes",
            Args::default(),
        )
        .await?;
        if ordered(
            world,
            &grace_minutes,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Int(0));
        }
        let oneshot_grace_seconds = world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?;
        let elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
        let ensure_aware = world.look_up("cron.jobs:_ensure_aware").await?;
        let hermes_now = world.look_up("cron.jobs:_hermes_now").await?;
        let is_job_runnable = world.look_up("cron.jobs:is_job_runnable").await?;
        let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
        if now.is_none() {
            now = world.call(&hermes_now, "__call__", Args::default()).await?;
        }
        let mut fired = Val::Int(0);
        let mut due_dt = Val::None;
        let mut claimed = Val::None;
        let mut exc = Val::None;
        let mut each_3 = Each::of(
            world,
            &world.call(&load_jobs, "__call__", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let job = thing_4;
            if !(world
                .is_true(
                    &world
                        .call(&is_job_runnable, "__call__", Args::new([job.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let next_run_at = world
                .call(&job, "get", Args::new([text("next_run_at")]))
                .await?;
            if !world.is_true(&next_run_at).await? {
                continue;
            }
            let mut done_5 = block(async {
                due_dt = world
                    .call(
                        &ensure_aware,
                        "__call__",
                        Args::new([world
                            .call(&datetime, "fromisoformat", Args::new([next_run_at.clone()]))
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let overdue_seconds = world
                .call(
                    &elapsed_seconds,
                    "__call__",
                    Args::new([now.clone(), due_dt.clone()]),
                )
                .await?;
            if ordered(
                world,
                &overdue_seconds,
                &op(world, Op::Mul, &grace_minutes, &Val::Int(60)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                continue;
            }
            let job_id = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_7 = world.call(&job, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let schedule = {
                let first_8 = world
                    .call(&job, "get", Args::new([text("schedule")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    NewDict::default().done()
                }
            };
            if (equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_10 = world
                            .call(&schedule, "get", Args::new([text("kind")]))
                            .await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &text("once"),
            )
            .await?)
                && (ordered(
                    world,
                    &overdue_seconds,
                    &oneshot_grace_seconds,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&world.look_up("cron.scheduler_provider:logger").await?, "warning", Args::new([text("Misfire catch-up: one-shot job %s (%s) was due %s (%.0f min overdue) — outside the %ss one-shot grace window, not firing."), job_id.clone(), { let first_9 = world.call(&job, "get", Args::new([text("name")])).await?;
if world.is_true(&first_9).await? { first_9 } else { text("unnamed") } }, next_run_at.clone(), op(world, Op::Div, &overdue_seconds, &Val::Int(60)).await?, oneshot_grace_seconds.clone()])).await?;
                continue;
            }
            world.call(&world.look_up("cron.scheduler_provider:logger").await?, "warning", Args::new([text("Misfire catch-up: job %s (%s) was due %s (%.0f min overdue) and no external fire arrived — firing locally."), job_id.clone(), { let first_11 = world.call(&job, "get", Args::new([text("name")])).await?;
if world.is_true(&first_11).await? { first_11 } else { text("unnamed") } }, next_run_at.clone(), op(world, Op::Div, &overdue_seconds, &Val::Int(60)).await?])).await?;
            let mut done_12 = block(async {
                claimed = world
                    .call(&provider, "claim_fire", Args::new([job_id.clone()]))
                    .await?;
                if claimed.is_none() {
                    return Ok(Flow::Continue);
                }
                world
                    .call(
                        &call(
                            world,
                            "threading:Thread",
                            Args::default()
                                .with("target", world.get(&provider, "fire_claimed").await?)
                                .with("args", Val::tuple([claimed.clone()]))
                                .with("kwargs", {
                                    let new_13 = NewDict::default();
                                    new_13.put(text("adapters"), adapters.clone());
                                    new_13.put(text("loop"), loop_.clone());
                                    new_13.done()
                                })
                                .with("daemon", Val::Bool(true))
                                .with("name", {
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("cron-misfire-");
                                    shown_14 += &shown(
                                        world,
                                        &item(
                                            world,
                                            &job_id,
                                            &slice(world, Val::None, Val::Int(12), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_14)
                                }),
                        )
                        .await?,
                        "start",
                        Args::default(),
                    )
                    .await?;
                fired = change(world, Op::Add, &fired, &Val::Int(1)).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_12 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_15.clone());
                    done_12 = block(async {
                        world
                            .call(
                                &world.look_up("cron.scheduler_provider:logger").await?,
                                "warning",
                                Args::new([
                                    text("Misfire catch-up failed for job %s: %s: %s"),
                                    job_id.clone(),
                                    world
                                        .get(
                                            &call(world, "builtins:type", Args::new([exc.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(fired.clone())
    })
}

/// `cron.scheduler_provider:cron_registry_profile_count`
fn cron_registry_profile_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ticked = locals.take("ticked");
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let profiles_to_serve = world
            .look_up("hermes_cli.profiles:profiles_to_serve")
            .await?;
        let mut listed = Val::None;
        let mut done_1 = block(async {
            listed = world
                .call(
                    &profiles_to_serve,
                    "__call__",
                    Args::default()
                        .with("multiplex", Val::Bool(true))
                        .with("include_standalone", Val::Bool(true))
                        .with("include_parked", Val::Bool(true))
                        .with("include_run_elsewhere", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    listed = list(vec![]);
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
        call(
            world,
            "builtins:len",
            Args::new([set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &list({
                        let mut all_6 = Vec::new();
                        all_6.extend(world.items(&ticked).await?);
                        all_6.extend(world.items(&listed).await?);
                        all_6.push(Val::tuple([
                            {
                                let first_7 = world
                                    .call(&get_active_profile_name, "__call__", Args::default())
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("default")
                                }
                            },
                            Val::None,
                        ]));
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_5).await?;
                    let name = part_8;
                    let _home = part_9;
                    all_3.push(name.clone());
                }
                all_3
            })
            .await?]),
        )
        .await
    })
}

/// `cron.scheduler_provider:effective_cron_scheduler`
fn effective_cron_scheduler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut provider = locals.take("provider");
        let ticked = locals.take("ticked");
        provider = {
            let first_1 = provider.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "cron.scheduler_provider:resolve_cron_scheduler",
                    Args::default(),
                )
                .await?
            }
        };
        if world
            .is_instance(
                &provider,
                &world
                    .look_up("cron.scheduler_provider:InProcessCronScheduler")
                    .await?,
            )
            .await?
        {
            return Ok(provider.clone());
        }
        call(
            world,
            "cron.scheduler_provider:scheduler_for_profile_mode",
            Args::new([provider.clone()]).with(
                "multiplex_profiles",
                Val::Bool(
                    ordered(
                        world,
                        &call(
                            world,
                            "cron.scheduler_provider:cron_registry_profile_count",
                            Args::new([ticked.clone()]),
                        )
                        .await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                ),
            ),
        )
        .await
    })
}

/// `cron.scheduler_provider:disarm_external_schedules`
fn disarm_external_schedules(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let homes = locals.take("homes");
        let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
        let launch_body = world
            .look_up("tui_gateway.launch_profile_policy:launch_body")
            .await?;
        let launch_profile_scope_if_multiplexed = world
            .look_up("tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed")
            .await?;
        let job_ids = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &homes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let home = part_4;
            let mut done_5 = block(async {
                let scope_6 = call(
                    world,
                    "cron.scheduler_provider:_profile_cron_scope",
                    Args::new([home.clone()]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    world
                        .call(
                            &job_ids,
                            "update",
                            Args::new([list({
                                let mut all_8 = Vec::new();
                                let mut each_9 = Each::of(
                                    world,
                                    &world.call(&load_jobs, "__call__", Args::default()).await?,
                                )
                                .await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let job = thing_10;
                                    if !(world
                                        .is_true(
                                            &world
                                                .call(&job, "get", Args::new([text("id")]))
                                                .await?,
                                        )
                                        .await?)
                                    {
                                        continue;
                                    }
                                    all_8.push(
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([item(world, &job, &text("id")).await?]),
                                        )
                                        .await?,
                                    );
                                }
                                all_8
                            })]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_5 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("cron.scheduler_provider:logger").await?,
                                "warning",
                                Args::new([
                                    text("cron: could not read profile %s's jobs to disarm them"),
                                    name.clone(),
                                ])
                                .with("exc_info", error_11.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let mut failed = Val::Int(0);
        let scope_12 = world
            .call(&launch_body, "__call__", Args::default())
            .await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            let scope_14 = world
                .call(
                    &launch_profile_scope_if_multiplexed,
                    "__call__",
                    Args::default(),
                )
                .await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                let mut each_16 = Each::of(world, &job_ids).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let job_id = thing_17;
                    let mut done_18 = block(async {
                        world
                            .call(&provider, "unregister_job", Args::new([job_id.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_19) = &done_18 {
                        let error_19 = error_19.clone();
                        if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                            done_18 = block(async {
                                failed = change(world, Op::Add, &failed, &Val::Int(1)).await?;
                                world
                                    .call(
                                        &world.look_up("cron.scheduler_provider:logger").await?,
                                        "debug",
                                        Args::new([
                                            text("cron.provider '%s' failed to disarm %s"),
                                            world.get(&provider, "name").await?,
                                            job_id.clone(),
                                        ])
                                        .with("exc_info", error_19.clone()),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_18? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_14, done_15).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("cron.scheduler_provider:logger").await?, "info", Args::new([text("cron.provider '%s': disarmed %d of %d job trigger(s); the built-in ticker fires them"), world.get(&provider, "name").await?, op(world, Op::Sub, &call(world, "builtins:len", Args::new([job_ids.clone()])).await?, &failed).await?, call(world, "builtins:len", Args::new([job_ids.clone()])).await?])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_provider:_note_tick_failure",
        note_tick_failure
    ),
    code!(
        "cron.scheduler_provider:_existing_profile_homes",
        existing_profile_homes
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.claim_fire",
        cron_scheduler_claim_fire
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.fire_claimed",
        cron_scheduler_fire_claimed
    ),
    code!(
        "cron.scheduler_provider:profile_delivery_adapters",
        profile_delivery_adapters
    ),
    code!(
        "cron.scheduler_provider:fire_overdue_jobs",
        fire_overdue_jobs
    ),
    code!(
        "cron.scheduler_provider:cron_registry_profile_count",
        cron_registry_profile_count
    ),
    code!(
        "cron.scheduler_provider:effective_cron_scheduler",
        effective_cron_scheduler
    ),
    code!(
        "cron.scheduler_provider:disarm_external_schedules",
        disarm_external_schedules
    ),
];
