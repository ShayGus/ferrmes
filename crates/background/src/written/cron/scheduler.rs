//! `cron.scheduler` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler:CronTickYielded.__init__`
fn cron_tick_yielded_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let boot_rev = locals.take("boot_rev");
        let disk_rev = locals.take("disk_rev");
        world.set(&this, "boot_rev", boot_rev.clone()).await?;
        world.set(&this, "disk_rev", disk_rev.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("cron.scheduler:CronTickYielded"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str(
                        "Cron tick yielded to a fresh gateway process (stale code: booted on ",
                    );
                    shown_1 += &shown(world, &boot_rev, ' ', "").await?;
                    shown_1.push_str(", disk is at ");
                    shown_1 += &shown(world, &disk_rev, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_failure_repeat_alert_hours`
fn failure_repeat_alert_hours(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_config_number = world.look_up("cron.jobs:_cron_config_number").await?;
        world
            .call(
                &cron_config_number,
                "__call__",
                Args::new([
                    text("failure_repeat_alert_hours"),
                    world
                        .look_up("cron.scheduler:DEFAULT_FAILURE_REPEAT_ALERT_HOURS")
                        .await?,
                    world.name("builtins:float")?,
                ]),
            )
            .await
    })
}

/// `cron.scheduler:_is_cron_silence_response`
fn is_cron_silence_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let is_autonomous_silence_response = world
            .look_up("gateway.response_filters:is_autonomous_silence_response")
            .await?;
        world
            .call(
                &is_autonomous_silence_response,
                "__call__",
                Args::new([text_.clone()]),
            )
            .await
    })
}

/// `cron.scheduler:_inflight_key`
fn inflight_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let home = locals.take("home");
        Ok(Val::tuple([
            if !home.is_none() {
                call(
                    world,
                    "cron.scheduler:hermes_home_key",
                    Args::new([home.clone()]),
                )
                .await?
            } else {
                call(
                    world,
                    "cron.scheduler:hermes_home_key",
                    Args::new([
                        call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                    ]),
                )
                .await?
            },
            job_id.clone(),
        ]))
    })
}

/// `cron.scheduler:_remember_inflight_home`
fn remember_inflight_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let new_1 = home.clone();
        put_item(
            world,
            &world.look_up("cron.scheduler:_inflight_home_paths").await?,
            &call(
                world,
                "cron.scheduler:hermes_home_key",
                Args::new([home.clone()]),
            )
            .await?,
            new_1,
        )
        .await?;
        Ok(home.clone())
    })
}

/// `cron.scheduler:_inflight_home_path`
fn inflight_home_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home_key = locals.take("home_key");
        Ok({
            let first_1 = world
                .call(
                    &world.look_up("cron.scheduler:_inflight_home_paths").await?,
                    "get",
                    Args::new([home_key.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "cron.scheduler:Path", Args::new([home_key.clone()])).await?
            }
        })
    })
}

/// `cron.scheduler:_record_forced_release`
fn record_forced_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let name = locals.take("name");
        let age_seconds = locals.take("age_seconds");
        let allowance_seconds = locals.take("allowance_seconds");
        let entry = {
            let new_1 = NewDict::default();
            new_1.put(text("job_id"), job_id.clone());
            new_1.put(text("name"), name.clone());
            new_1.put(
                text("age_seconds"),
                call(
                    world,
                    "builtins:round",
                    Args::new([age_seconds.clone(), Val::Int(1)]),
                )
                .await?,
            );
            new_1.put(
                text("allowance_seconds"),
                call(
                    world,
                    "builtins:round",
                    Args::new([allowance_seconds.clone(), Val::Int(1)]),
                )
                .await?,
            );
            new_1.put(
                text("at"),
                world
                    .call(
                        &call(world, "cron.scheduler:_hermes_now", Args::default()).await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        let scope_2 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            world
                .call(
                    &world.look_up("cron.scheduler:_forced_releases").await?,
                    "append",
                    Args::new([entry.clone()]),
                )
                .await?;
            remove_item(
                world,
                &world.look_up("cron.scheduler:_forced_releases").await?,
                &slice(
                    world,
                    Val::None,
                    negative(
                        world,
                        &world
                            .look_up("cron.scheduler:_FORCED_RELEASE_HISTORY")
                            .await?,
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        let mut done_4 = block(async {
            let path = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                    &text("cron"),
                )
                .await?,
                &text("inflight_forced_releases.jsonl"),
            )
            .await?;
            call(
                world,
                "cron.scheduler:_ensure_cron_dir",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
            let scope_5 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("a")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let fh = entered_7;
                world
                    .call(
                        &fh,
                        "write",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(world, "json:dumps", Args::new([entry.clone()])).await?,
                            &text("\n"),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_8.clone());
                done_4 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not append forced-release record: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_latest_executions_for_releasable_claims`
fn latest_executions_for_releasable_claims(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let local_home = call(
            world,
            "cron.scheduler:hermes_home_key",
            Args::new([call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?]),
        )
        .await?;
        let mut claim_futures = Val::None;
        let scope_1 = world.look_up("cron.scheduler:_running_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            claim_futures = {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(
                    world,
                    &world.look_up("cron.scheduler:_running_job_ids").await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key = thing_5;
                    if !(equal(world, &item(world, &key, &Val::Int(0)).await?, &local_home).await?)
                    {
                        continue;
                    }
                    new_3.put(
                        item(world, &key, &Val::Int(1)).await?,
                        world
                            .call(
                                &world.look_up("cron.scheduler:_running_futures").await?,
                                "get",
                                Args::new([key.clone()]),
                            )
                            .await?,
                    );
                }
                new_3.done()
            };
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let candidates = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &world.call(&claim_futures, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let job_id = part_9;
                let fut = part_10;
                if !(fut.is_none()
                    || (is_same(
                        &fut,
                        &world.look_up("cron.scheduler:_FUTURE_PENDING").await?,
                    ))
                    || world
                        .is_true(&world.call(&fut, "done", Args::default()).await?)
                        .await?)
                {
                    continue;
                }
                all_6.push(job_id.clone());
            }
            all_6
        });
        if !world.is_true(&candidates).await? {
            return Ok(NewDict::default().done());
        }
        let mut done_11 = block(async {
            let latest_execs = world.look_up("cron.executions:latest_executions").await?;
            return Ok(Flow::Return(
                world
                    .call(&latest_execs, "__call__", Args::new([candidates.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_11 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_11? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_row_belongs_to_claim`
fn row_belongs_to_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let claim_started = locals.take("claim_started");
        let claimed_at = world
            .call(&row, "get", Args::new([text("claimed_at")]))
            .await?;
        if !world.is_true(&claimed_at).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let ensure_aware_ts = world.look_up("cron.jobs:_ensure_aware").await?;
            let row_ts = world
                .call(
                    &ensure_aware_ts,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.look_up("cron.scheduler:datetime").await?,
                            "fromisoformat",
                            Args::new([claimed_at.clone()]),
                        )
                        .await?]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world.call(&row_ts, "timestamp", Args::default()).await?,
                    &claim_started,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            )));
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
                    world.name("builtins:OSError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_record_stale_release`
fn record_stale_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let job_id = locals.take("job_id");
        let age = locals.take("age");
        let allowance = locals.take("allowance");
        let fut = locals.take("fut");
        let reason = locals.take("reason");
        let name = {
            let first_1 = world.call(&job, "get", Args::new([text("name")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                job_id.clone()
            }
        };
        let future_state = if is_same(
            &fut,
            &world.look_up("cron.scheduler:_FUTURE_PENDING").await?,
        ) {
            text("pending")
        } else {
            if fut.is_none() {
                text("missing")
            } else {
                text("finished")
            }
        };
        world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("cron.inflight.forced_release event=forced_release reason=%s job='%s' id=%s age=%.0fs allowance=%.0fs future=%s — stale in-flight claim released; the job was skipping every fire with 'already running'"), reason.clone(), name.clone(), job_id.clone(), age.clone(), allowance.clone(), future_state.clone()])).await?;
        call(
            world,
            "cron.scheduler:_record_forced_release",
            Args::new([job_id.clone(), name.clone(), age.clone(), allowance.clone()]),
        )
        .await?;
        if equal(world, &reason, &text("ledger-terminal")).await? {
            return Ok(Val::None);
        }
        let repeat = {
            let first_2 = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        if world
            .is_instance(&repeat, &world.name("builtins:dict")?)
            .await?
            && (!world
                .call(&repeat, "get", Args::new([text("times")]))
                .await?
                .is_none())
        {
            world.call(&world.look_up("cron.scheduler:logger").await?, "warning", Args::new([text("cron.inflight.forced_release.job_untouched job='%s' id=%s — finite-repeat job released without mark_job_run (repeat budget preserved); row left in place so it re-fires normally"), name.clone(), job_id.clone()])).await?;
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            call(
                world,
                "cron.scheduler:mark_job_run",
                Args::new([job_id.clone(), Val::Bool(false), {
                    let mut shown_4 = String::new();
                    shown_4.push_str("Stale in-flight claim force-released after ");
                    shown_4 += &shown(
                        world,
                        &op(world, Op::Div, &age, &Val::Int(60)).await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_4.push_str("m (allowance ");
                    shown_4 += &shown(
                        world,
                        &op(world, Op::Div, &allowance, &Val::Int(60)).await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_4
                        .push_str("m); previous run never released the scheduler in-flight guard");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_5.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Could not record forced release for job %s: %s"),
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
        done_3?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_cron_inactivity_seconds`
fn cron_inactivity_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = world
            .call(
                &call(
                    world,
                    "cron.scheduler:cron_env_setting",
                    Args::new([text("HERMES_CRON_TIMEOUT")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::Float(600.0));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:float", Args::new([raw.clone()])).await?,
            ));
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
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Invalid HERMES_CRON_TIMEOUT=%r; using default 600s"),
                                raw.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Float(600.0)));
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

/// `cron.scheduler:_interpreter_shutting_down`
fn interpreter_shutting_down(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let interpreter_shutting_down = world
            .look_up("agent.interpreter_shutdown:interpreter_shutting_down")
            .await?;
        world
            .call(
                &interpreter_shutting_down,
                "__call__",
                Args::new([exc.clone()]),
            )
            .await
    })
}

/// `cron.scheduler:_is_fd_exhaustion_text`
fn is_fd_exhaustion_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let lowered = world.call(&text_, "lower", Args::default()).await?;
        Ok(Val::Bool(
            (contains(world, &lowered, &text("too many open files")).await?)
                || (contains(world, &lowered, &text("emfile")).await?),
        ))
    })
}

/// `cron.scheduler:_cron_cleanup_timeout_seconds`
fn cron_cleanup_timeout_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = Val::Float(10.0);
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let cfg = {
                let first_2 = world
                    .call(&load_config, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            let cron_cfg = if world
                .is_instance(&cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &cfg,
                        "get",
                        Args::new([text("cron"), NewDict::default().done()]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            let configured = world
                .call(
                    &cron_cfg,
                    "get",
                    Args::new([text("cleanup_timeout_seconds")]),
                )
                .await?;
            if !configured.is_none() {
                let timeout =
                    call(world, "builtins:float", Args::new([configured.clone()])).await?;
                if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                    return Ok(Flow::Return(timeout.clone()));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([
                                text("Failed to load cron cleanup timeout from config: %s"),
                                exc.clone(),
                            ]),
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
        Ok(default.clone())
    })
}

/// `cron.scheduler:_run_cron_cleanup_with_timeout`
fn run_cron_cleanup_with_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cleanup = locals.shared("cleanup");
        let job_id = locals.take("job_id");
        let label = locals.take("label");
        let timeout_seconds = locals.take("timeout_seconds");
        let timeout = if timeout_seconds.is_none() {
            call(
                world,
                "cron.scheduler:_cron_cleanup_timeout_seconds",
                Args::default(),
            )
            .await?
        } else {
            call(
                world,
                "builtins:float",
                Args::new([timeout_seconds.clone()]),
            )
            .await?
        };
        if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            let mut done_1 = block(async {
                world
                    .call(&cleanup.get(), "__call__", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:Exception")?,
                        world.name("builtins:KeyboardInterrupt")?,
                    ]),
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("cron.scheduler:logger").await?,
                                "debug",
                                Args::new([
                                    text("Job '%s': %s failed: %s"),
                                    job_id.clone(),
                                    label.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let done = Shared::of(call(world, "threading:Event", Args::default()).await?);
        let error = Shared::of(list(vec![]));
        let runner = world.closure(
            "cron.scheduler:_run_cron_cleanup_with_timeout.<locals>._runner",
            &[],
            run_cron_cleanup_with_timeout_runner,
            vec![],
            &[("cleanup", &cleanup), ("done", &done), ("error", &error)],
        );
        let worker = call(
            world,
            "threading:Thread",
            Args::default()
                .with(
                    "target",
                    call(
                        world,
                        "cron.scheduler:ctx_bound",
                        Args::new([runner.clone()]),
                    )
                    .await?,
                )
                .with("name", {
                    let mut shown_3 = String::new();
                    shown_3.push_str("cron-cleanup-");
                    shown_3 += &shown(world, &job_id, ' ', "").await?;
                    Val::from(shown_3)
                })
                .with("daemon", Val::Bool(true)),
        )
        .await?;
        world.call(&worker, "start", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(&done.get(), "wait", Args::new([timeout.clone()]))
                    .await?,
            )
            .await?)
        {
            world.call(&world.look_up("cron.scheduler:logger").await?, "error", Args::new([text("Job '%s': %s exceeded %.1fs; abandoning cleanup so future runs remain dispatchable"), job_id.clone(), label.clone(), timeout.clone()])).await?;
            return Ok(Val::Bool(false));
        }
        if world.is_true(&error.get()).await? {
            world
                .call(
                    &world.look_up("cron.scheduler:logger").await?,
                    "debug",
                    Args::new([
                        text("Job '%s': %s failed: %s"),
                        job_id.clone(),
                        label.clone(),
                        item(world, &error.get(), &Val::Int(0)).await?,
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.scheduler:_run_cron_cleanup_with_timeout.<locals>._runner`
fn run_cron_cleanup_with_timeout_runner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cleanup = locals.shared("cleanup");
        let done = locals.shared("done");
        let error = locals.shared("error");
        let mut done_1 = block(async {
            world
                .call(&cleanup.get(), "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(&error.get(), "append", Args::new([exc.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world.call(&done.get(), "set", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_load_cron_job_config`
fn load_cron_job_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let job_id = locals.take("job_id");
        let job_name = locals.take("job_name");
        let trial_model = world.look_up("hermes_cli.anon_auth:trial_model").await?;
        let mut model = {
            let first_2 = world.call(&job, "get", Args::new([text("model")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(
                        world,
                        "cron.scheduler:cron_env_setting",
                        Args::new([text("HERMES_MODEL")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }
            }
        };
        let mut cron_default_provider = text("");
        let mut cfg = NewDict::default().done();
        let mut model_cfg = NewDict::default().done();
        let mut done_3 = block(async {
            let config_exists = world
                .look_up("hermes_cli.config_backend:config_exists")
                .await?;
            let load_user_config_effective = world
                .look_up("hermes_cli.config_effective:load_user_config_effective")
                .await?;
            let cfg_path = op(
                world,
                Op::Div,
                &call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                &text("config.yaml"),
            )
            .await?;
            let has_user_config = world
                .call(&config_exists, "__call__", Args::new([cfg_path.clone()]))
                .await?;
            if world
                .is_true(&{
                    cfg = world
                        .call(
                            &load_user_config_effective,
                            "__call__",
                            Args::new([cfg_path.clone()]),
                        )
                        .await?;
                    cfg.clone()
                })
                .await?
            {
                model_cfg = {
                    let first_4 = world.call(&cfg, "get", Args::new([text("model")])).await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        NewDict::default().done()
                    }
                };
                let cron_cfg_for_model = {
                    let first_5 = world.call(&cfg, "get", Args::new([text("cron")])).await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        NewDict::default().done()
                    }
                };
                let mut cron_default_model = text("");
                if world
                    .is_instance(&cron_cfg_for_model, &world.name("builtins:dict")?)
                    .await?
                {
                    if !world.is_true(&has_user_config).await? {
                        world
                            .call(
                                &cron_cfg_for_model,
                                "pop",
                                Args::new([text("allow_agent_scheduling"), Val::None]),
                            )
                            .await?;
                    }
                    cron_default_model = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_6 = world
                                        .call(
                                            &cron_cfg_for_model,
                                            "get",
                                            Args::new([text("model")]),
                                        )
                                        .await?;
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
                    cron_default_provider = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_7 = world
                                        .call(
                                            &cron_cfg_for_model,
                                            "get",
                                            Args::new([text("model_provider")]),
                                        )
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
                }
                if !(world
                    .is_true(&world.call(&job, "get", Args::new([text("model")])).await?)
                    .await?)
                {
                    let main = if world
                        .is_instance(&model_cfg, &world.name("builtins:str")?)
                        .await?
                    {
                        model_cfg.clone()
                    } else {
                        if world
                            .is_instance(&model_cfg, &world.name("builtins:dict")?)
                            .await?
                        {
                            {
                                let first_9 = world
                                    .call(&model_cfg, "get", Args::new([text("default")]))
                                    .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    {
                                        let first_8 = world
                                            .call(&model_cfg, "get", Args::new([text("model")]))
                                            .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            world
                                                .call(&model_cfg, "get", Args::new([text("name")]))
                                                .await?
                                        }
                                    }
                                }
                            }
                        } else {
                            text("")
                        }
                    };
                    model = {
                        let first_12 = cron_default_model.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            {
                                let first_10 = world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_11 = main.clone();
                                                if world.is_true(&first_11).await? {
                                                    first_11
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
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    model.clone()
                                }
                            }
                        }
                    };
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_3 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_13.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': failed to load config.yaml, using defaults: %s"),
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
        done_3?;
        model = {
            let first_14 = world
                .call(
                    &if world
                        .is_instance(&model, &world.name("builtins:str")?)
                        .await?
                    {
                        model.clone()
                    } else {
                        text("")
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_14).await? {
                first_14
            } else {
                world
                    .call(&trial_model, "__call__", Args::default())
                    .await?
            }
        };
        if !world.is_true(&model).await? {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_15 = String::new();
shown_15.push_str("Cron job '");
shown_15 += &shown(world, &job_name, ' ', "").await?;
shown_15.push_str("' has no model configured (job.model=");
shown_15 += &shown(world, &world.call(&job, "get", Args::new([text("model")])).await?, 'r', "").await?;
shown_15.push_str(", HERMES_MODEL=");
shown_15 += &shown(world, &call(world, "cron.scheduler:cron_env_setting", Args::new([text("HERMES_MODEL")])).await?, 'r', "").await?;
shown_15.push_str(", config.yaml model.default missing or empty). Set a per-job model via `hermes cron edit ");
shown_15 += &shown(world, &job_id, ' ', "").await?;
shown_15.push_str(" --model <name>` or set a default with `hermes model <name>`.");
Val::from(shown_15) }])).await?).await);
        }
        let scope_16 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_16).await?;
        let done_17 = block(async {
            let apply_ipv4_preference = world
                .look_up("hermes_constants:apply_ipv4_preference")
                .await?;
            let net_cfg = world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("network"), NewDict::default().done()]),
                )
                .await?;
            if world
                .is_instance(&net_cfg, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&net_cfg, "get", Args::new([text("force_ipv4")]))
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &apply_ipv4_preference,
                        "__call__",
                        Args::default().with("force", Val::Bool(true)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_16, done_17).await?;
        call(
            world,
            "cron.scheduler:_CronJobConfig",
            Args::new([
                cfg.clone(),
                model.clone(),
                model_cfg.clone(),
                cron_default_provider.clone(),
            ]),
        )
        .await
    })
}

/// `cron.scheduler:_load_prefill_messages`
fn load_prefill_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let job_id = locals.take("job_id");
        let agent_cfg = if world
            .is_instance(
                &world
                    .call(
                        &cfg,
                        "get",
                        Args::new([text("agent"), NewDict::default().done()]),
                    )
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("agent"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        let prefill_file = {
            let first_2 = call(
                world,
                "cron.scheduler:cron_env_setting",
                Args::new([text("HERMES_PREFILL_MESSAGES_FILE")]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &cfg,
                            "get",
                            Args::new([text("prefill_messages_file"), text("")]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &agent_cfg,
                                "get",
                                Args::new([text("prefill_messages_file"), text("")]),
                            )
                            .await?
                    }
                }
            }
        };
        if !world.is_true(&prefill_file).await? {
            return Ok(Val::None);
        }
        let mut pfpath = world
            .call(
                &call(
                    world,
                    "cron.scheduler:Path",
                    Args::new([prefill_file.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(&world.call(&pfpath, "is_absolute", Args::default()).await?)
            .await?)
        {
            pfpath = op(
                world,
                Op::Div,
                &call(world, "cron.scheduler:_get_hermes_home", Args::default()).await?,
                &pfpath,
            )
            .await?;
        }
        if !(world
            .is_true(&world.call(&pfpath, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            let mut prefill_messages = Val::None;
            let scope_4 = call(
                world,
                "builtins:open",
                Args::new([pfpath.clone(), text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let pf = entered_6;
                prefill_messages = call(world, "json:load", Args::new([pf.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&prefill_messages, &world.name("builtins:list")?)
                    .await?
                {
                    prefill_messages.clone()
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_7.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': failed to parse prefill messages file '%s': %s"),
                                job_id.clone(),
                                pfpath.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_teardown_cron_agent`
fn teardown_cron_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        let job_id = locals.shared("job_id");
        let timeout_seconds = locals.take("timeout_seconds");
        let cleanup_agent = world.closure(
            "cron.scheduler:_teardown_cron_agent.<locals>._cleanup_agent",
            &[],
            teardown_cron_agent_cleanup_agent,
            vec![],
            &[("agent", &agent), ("job_id", &job_id)],
        );
        call(
            world,
            "cron.scheduler:_run_cron_cleanup_with_timeout",
            Args::new([cleanup_agent.clone()])
                .with("job_id", job_id.get())
                .with("label", text("agent resource teardown"))
                .with("timeout_seconds", timeout_seconds.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_teardown_cron_agent.<locals>._cleanup_agent`
fn teardown_cron_agent_cleanup_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        let job_id = locals.shared("job_id");
        let mut e = Val::None;
        let mut done_1 = block(async {
            if !agent.get().is_none() {
                world.call(&agent.get(), "close", Args::default()).await?;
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
                    world.name("builtins:Exception")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': failed to close agent resources: %s"),
                                job_id.get(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
            let cleanup_stale_async_clients = world
                .look_up("agent.auxiliary_client:cleanup_stale_async_clients")
                .await?;
            world
                .call(&cleanup_stale_async_clients, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': failed to reap stale auxiliary clients: %s"),
                                job_id.get(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:_run_external_worker_payload`
fn run_external_worker_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload_path = locals.take("payload_path");
        let ack_path = locals.take("ack_path");
        let mut payload = Val::None;
        let mut job = Val::None;
        let mut profile_home = Val::None;
        let mut execution_id = Val::None;
        let mut done_1 = block(async {
            payload = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &payload_path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            job = item(world, &payload, &text("job")).await?;
            profile_home = world
                .call(
                    &call(
                        world,
                        "cron.scheduler:Path",
                        Args::new([item(world, &payload, &text("profile_home")).await?]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            execution_id = call(
                world,
                "builtins:str",
                Args::new([item(world, &job, &text("execution_id")).await?]),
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
                            "exception",
                            Args::new([
                                text("Cron external worker could not load payload %s"),
                                payload_path.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            let mut done_4 = block(async {
                world
                    .call(
                        &payload_path,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_4?;
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let build_profile_secret_scope = world
            .look_up("agent.secret_scope:build_profile_secret_scope")
            .await?;
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        let reset_secret_scope = world
            .look_up("agent.secret_scope:reset_secret_scope")
            .await?;
        let set_multiplex_active = world
            .look_up("agent.secret_scope:set_multiplex_active")
            .await?;
        let set_secret_scope = world.look_up("agent.secret_scope:set_secret_scope").await?;
        let adopt_with_retry = world
            .look_up("cron.scheduler_adoption:adopt_with_retry")
            .await?;
        let hydrate_profile_secret_sources = world
            .look_up("hermes_cli.env_loader:hydrate_profile_secret_sources")
            .await?;
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let previous_multiplex = world
            .call(&is_multiplex_active, "__call__", Args::default())
            .await?;
        let value_6 = Val::None;
        let mut home_token = value_6.clone();
        let mut secret_token = value_6.clone();
        let done_7 = block(async {
home_token = world.call(&set_hermes_home_override, "__call__", Args::new([profile_home.clone()])).await?;
let multiplex_active = call(world, "builtins:bool", Args::new([world.call(&payload, "get", Args::new([text("multiplex_active"), Val::Bool(false)])).await?])).await?;
world.call(&set_multiplex_active, "__call__", Args::new([multiplex_active.clone()])).await?;
let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
world.call(&discover_plugins, "__call__", Args::default()).await?;
world.call(&hydrate_profile_secret_sources, "__call__", Args::new([profile_home.clone()])).await?;
secret_token = world.call(&set_secret_scope, "__call__", Args::new([world.call(&build_profile_secret_scope, "__call__", Args::new([profile_home.clone()])).await?]).with("profile_home", call(world, "builtins:str", Args::new([profile_home.clone()])).await?)).await?;
let gatewaystartupmixin = world.look_up("gateway.run_startup:GatewayStartupMixin").await?;
world.call(&gatewaystartupmixin, "_register_config_hooks", Args::new([text("Cron external worker: config hook registration failed")]).with("level", world.look_up("logging:WARNING").await?)).await?;
let scope_8 = call(world, "cron.scheduler:use_cron_store", Args::new([profile_home.clone()])).await?;
enter(world, &scope_8).await?;
let done_9 = block(async {
if world.call(&adopt_with_retry, "__call__", Args::new([execution_id.clone()])).await?.is_none() {
world.call(&world.look_up("cron.scheduler:logger").await?, "error", Args::new([text("Cron external worker refused execution %s: durable ownership could not be established"), execution_id.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let mut done_10 = block(async {
world.call(&world.get(&ack_path, "parent").await?, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(true))).await?;
let ack_tmp_path = world.call(&ack_path, "with_name", Args::new([{ let mut shown_11 = String::new();
shown_11 += &shown(world, &world.get(&ack_path, "name").await?, ' ', "").await?;
shown_11.push_str(".tmp");
shown_11 += &shown(world, &call(world, "os:getpid", Args::default()).await?, ' ', "").await?;
Val::from(shown_11) }])).await?;
let fd = call(world, "os:open", Args::new([ack_tmp_path.clone(), op(world, Op::Or, &op(world, Op::Or, &world.look_up("os:O_WRONLY").await?, &world.look_up("os:O_CREAT").await?).await?, &world.look_up("os:O_EXCL").await?).await?, Val::Int(384)])).await?;
let mut done_12 = block(async {
let scope_13 = call(world, "os:fdopen", Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8"))).await?;
let entered_15 = enter(world, &scope_13).await?;
let done_14 = block(async {
let ack_file = entered_15;
call(world, "json:dump", Args::new([{ let new_16 = NewDict::default();
new_16.put(text("pid"), call(world, "os:getpid", Args::default()).await?);
new_16.put(text("execution_id"), execution_id.clone());
new_16.done() }, ack_file.clone()])).await?;
world.call(&ack_file, "flush", Args::default()).await?;
call(world, "os:fsync", Args::new([world.call(&ack_file, "fileno", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_13, done_14).await?;
call(world, "os:replace", Args::new([ack_tmp_path.clone(), ack_path.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_17) = &done_12 {
let error_17 = error_17.clone();
if takes(world, &error_17, &world.name("builtins:BaseException")?).await? {
done_12 = block(async {
world.call(&ack_tmp_path, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
return Err(error_17.clone());
}).await;
}
}
done_12?;
Ok(Flow::Next)
}).await;
if let Err(error_18) = &done_10 {
let error_18 = error_18.clone();
if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
done_10 = block(async {
world.call(&world.look_up("cron.scheduler:logger").await?, "exception", Args::new([text("Cron external worker could not publish ready acknowledgement for %s"), execution_id.clone()]).with("exc_info", error_18.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_10? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
if !(world.is_true(&call(world, "cron.scheduler:adopt_worker_fire_claim", Args::new([job.clone(), execution_id.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
let old_external_execution = call(world, "os:environ.get", Args::new([text("_HERMES_CRON_EXTERNAL_WORKER")])).await?;
let new_19 = execution_id.clone();
put_item(world, &world.look_up("os:environ").await?, &text("_HERMES_CRON_EXTERNAL_WORKER"), new_19).await?;
let done_20 = block(async {
let completed = call(world, "cron.scheduler:run_one_job", Args::new([job.clone()]).with("adapters", Val::None).with("loop", Val::None).with("verbose", Val::Bool(false))).await?;
let scope_21 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_21).await?;
let done_22 = block(async {
world.call(&world.call(&ack_path, "with_suffix", Args::new([text(".stderr")])).await?, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_21, done_22).await?;
return Ok(Flow::Return(completed.clone()));
}).await;
block(async {
if old_external_execution.is_none() {
call(world, "os:environ.pop", Args::new([text("_HERMES_CRON_EXTERNAL_WORKER"), Val::None])).await?;
}
else {
let new_24 = old_external_execution.clone();
put_item(world, &world.look_up("os:environ").await?, &text("_HERMES_CRON_EXTERNAL_WORKER"), new_24).await?;
}
Ok(Flow::Next)
}).await?;
match done_20? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_8, done_9).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        block(async {
            if !secret_token.is_none() {
                world
                    .call(
                        &reset_secret_scope,
                        "__call__",
                        Args::new([secret_token.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &set_multiplex_active,
                    "__call__",
                    Args::new([previous_multiplex.clone()]),
                )
                .await?;
            if !home_token.is_none() {
                world
                    .call(
                        &reset_hermes_home_override,
                        "__call__",
                        Args::new([home_token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler:_notify_provider_jobs_changed`
fn notify_provider_jobs_changed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let effective_cron_scheduler = world
                .look_up("cron.scheduler_provider:effective_cron_scheduler")
                .await?;
            world
                .call(
                    &world
                        .call(&effective_cron_scheduler, "__call__", Args::default())
                        .await?,
                    "on_jobs_changed",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler:logger").await?,
                            "debug",
                            Args::new([text("on_jobs_changed notify failed: %s"), e.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:CronSchedulerRegistrationError.__init__`
fn cron_scheduler_registration_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job = locals.take("job");
        let cause = locals.take("cause");
        world.set(&this, "job", job.clone()).await?;
        world.set(&this, "cause", cause.clone()).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("cron.scheduler:CronSchedulerRegistrationError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Cron job '");
shown_1 += &shown(world, &item(world, &job, &text("id")).await?, ' ', "").await?;
shown_1.push_str("' was saved, but its first scheduler registration failed (");
shown_1 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([cause.clone()])).await?, "__name__").await?, ' ', "").await?;
shown_1.push_str("). Do not create a duplicate. Pause/resume or update the job to retry registration.");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler:CronSchedulerRegistrationError.user_message`
fn cron_scheduler_registration_error_user_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let label = {
            let first_1 = world
                .call(
                    &world.get(&this, "job").await?,
                    "get",
                    Args::new([text("name")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                item(world, &world.get(&this, "job").await?, &text("id")).await?
            }
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Saved cron job '");
            shown_2 += &shown(world, &label, ' ', "").await?;
            shown_2.push_str("', but couldn't register it with the external scheduler yet. The job is kept — don't re-create it; pause/resume or edit it (e.g. via /cron) to retry registration.");
            Val::from(shown_2)
        })
    })
}

/// `cron.scheduler:CronSchedulerRegistrationError.to_dict`
fn cron_scheduler_registration_error_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("error"),
                call(world, "builtins:str", Args::new([this.clone()])).await?,
            );
            new_1.put(
                text("job_id"),
                item(world, &world.get(&this, "job").await?, &text("id")).await?,
            );
            new_1.put(text("job_saved"), Val::Bool(true));
            new_1.put(text("scheduler_registered"), Val::Bool(false));
            new_1.put(text("retry_create"), Val::Bool(false));
            new_1.done()
        })
    })
}

/// `cron.scheduler:create_job_with_scheduler_registration`
fn create_job_with_scheduler_registration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let create_job = world.look_up("cron.jobs:create_job").await?;
        let effective_cron_scheduler = world
            .look_up("cron.scheduler_provider:effective_cron_scheduler")
            .await?;
        let job = world
            .call(
                &create_job,
                "__call__",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                    .await?,
            )
            .await?)
        {
            return Ok(job.clone());
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world
                        .call(&effective_cron_scheduler, "__call__", Args::default())
                        .await?,
                    "register_job",
                    Args::new([job.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "cron.scheduler:CronSchedulerRegistrationError",
                            Args::new([job.clone(), exc.clone()]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(job.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler:CronTickYielded.__init__",
        cron_tick_yielded_init
    ),
    code!(
        "cron.scheduler:_failure_repeat_alert_hours",
        failure_repeat_alert_hours
    ),
    code!(
        "cron.scheduler:_is_cron_silence_response",
        is_cron_silence_response
    ),
    code!("cron.scheduler:_inflight_key", inflight_key),
    code!(
        "cron.scheduler:_remember_inflight_home",
        remember_inflight_home
    ),
    code!("cron.scheduler:_inflight_home_path", inflight_home_path),
    code!(
        "cron.scheduler:_record_forced_release",
        record_forced_release
    ),
    code!(
        "cron.scheduler:_latest_executions_for_releasable_claims",
        latest_executions_for_releasable_claims
    ),
    code!("cron.scheduler:_row_belongs_to_claim", row_belongs_to_claim),
    code!("cron.scheduler:_record_stale_release", record_stale_release),
    code!(
        "cron.scheduler:_cron_inactivity_seconds",
        cron_inactivity_seconds
    ),
    code!(
        "cron.scheduler:_interpreter_shutting_down",
        interpreter_shutting_down
    ),
    code!(
        "cron.scheduler:_is_fd_exhaustion_text",
        is_fd_exhaustion_text
    ),
    code!(
        "cron.scheduler:_cron_cleanup_timeout_seconds",
        cron_cleanup_timeout_seconds
    ),
    code!(
        "cron.scheduler:_run_cron_cleanup_with_timeout",
        run_cron_cleanup_with_timeout
    ),
    code!("cron.scheduler:_load_cron_job_config", load_cron_job_config),
    code!(
        "cron.scheduler:_load_prefill_messages",
        load_prefill_messages
    ),
    code!("cron.scheduler:_teardown_cron_agent", teardown_cron_agent),
    code!(
        "cron.scheduler:_run_external_worker_payload",
        run_external_worker_payload
    ),
    code!(
        "cron.scheduler:_notify_provider_jobs_changed",
        notify_provider_jobs_changed
    ),
    code!(
        "cron.scheduler:CronSchedulerRegistrationError.__init__",
        cron_scheduler_registration_error_init
    ),
    code!(
        "cron.scheduler:CronSchedulerRegistrationError.user_message",
        cron_scheduler_registration_error_user_message
    ),
    code!(
        "cron.scheduler:CronSchedulerRegistrationError.to_dict",
        cron_scheduler_registration_error_to_dict
    ),
    code!(
        "cron.scheduler:create_job_with_scheduler_registration",
        create_job_with_scheduler_registration
    ),
];
