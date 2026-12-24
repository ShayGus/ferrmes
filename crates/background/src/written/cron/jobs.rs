//! `cron.jobs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs:_ensure_croniter`
fn ensure_croniter(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if (world.look_up("cron.jobs:HAS_CRONITER").await?.is_none())
            && (ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &world.look_up("cron.jobs:_croniter_retry_at").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            let mut done_1 = block(async {
                let croniter = world.look_up("croniter:croniter").await?;
                put_global(world, "cron.jobs", "croniter", croniter.clone()).await?;
                put_global(world, "cron.jobs", "HAS_CRONITER", Val::Bool(true)).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                    done_1 = block(async {
                        put_global(
                            world,
                            "cron.jobs",
                            "_croniter_retry_at",
                            op(
                                world,
                                Op::Add,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &world.look_up("cron.jobs:_CRONITER_RETRY_SECONDS").await?,
                            )
                            .await?,
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        call(
            world,
            "builtins:bool",
            Args::new([world.look_up("cron.jobs:HAS_CRONITER").await?]),
        )
        .await
    })
}

/// `cron.jobs:_CronStorePaths.for_dir`
fn cron_store_paths_for_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let cron_dir = locals.take("cron_dir");
        world
            .call(
                &cls,
                "__call__",
                Args::new([
                    cron_dir.clone(),
                    op(world, Op::Div, &cron_dir, &text("jobs.json")).await?,
                    op(world, Op::Div, &cron_dir, &text("output")).await?,
                ]),
            )
            .await
    })
}

/// `cron.jobs:_SelfRemovalDelivery.__init__`
fn self_removal_delivery_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        world.set(&this, "job_id", job_id.clone()).await?;
        world.set(&this, "removed", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_current_cron_store`
fn current_cron_store(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_ = world
            .call(
                &world.look_up("cron.jobs:_cron_store_override").await?,
                "get",
                Args::default(),
            )
            .await?;
        if !override_.is_none() {
            return Ok(override_.clone());
        }
        let live_constants = call(
            world,
            "cron.jobs:_CronStorePaths",
            Args::new([
                world.look_up("cron.jobs:CRON_DIR").await?,
                world.look_up("cron.jobs:JOBS_FILE").await?,
                world.look_up("cron.jobs:OUTPUT_DIR").await?,
            ]),
        )
        .await?;
        if !equal(
            world,
            &live_constants,
            &world.look_up("cron.jobs:_IMPORT_STORE").await?,
        )
        .await?
        {
            return Ok(live_constants.clone());
        }
        let home = world
            .call(
                &call(world, "cron.jobs:get_hermes_home", Args::default()).await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if equal(world, &home, &world.look_up("cron.jobs:HERMES_DIR").await?).await? {
            return Ok(live_constants.clone());
        }
        world
            .call(
                &world.look_up("cron.jobs:_CronStorePaths").await?,
                "for_dir",
                Args::new([op(world, Op::Div, &home, &text("cron")).await?]),
            )
            .await
    })
}

/// `cron.jobs:_oneshot_run_claim_ttl_seconds`
fn oneshot_run_claim_ttl_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = world
            .call(
                &call(
                    world,
                    "cron.jobs:cron_env_setting",
                    Args::new([text("HERMES_CRON_TIMEOUT")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut timeout = Val::None;
        let mut done_1 = block(async {
            timeout = if world.is_true(&raw).await? {
                call(world, "builtins:float", Args::new([raw.clone()])).await?
            } else {
                world
                    .look_up("cron.jobs:_DEFAULT_CRON_INACTIVITY_TIMEOUT")
                    .await?
            };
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
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    timeout = world
                        .look_up("cron.jobs:_DEFAULT_CRON_INACTIVITY_TIMEOUT")
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return call(
                world,
                "builtins:float",
                Args::new([world
                    .look_up("cron.jobs:ONESHOT_RUN_CLAIM_TTL_SECONDS")
                    .await?]),
            )
            .await;
        }
        call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Mul,
                    &timeout,
                    &world
                        .look_up("cron.jobs:CLAIM_TTL_INACTIVITY_HEADROOM")
                        .await?,
                )
                .await?,
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .look_up("cron.jobs:ONESHOT_RUN_CLAIM_TTL_SECONDS")
                        .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `cron.jobs:_job_running_in_this_process`
fn job_running_in_this_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let mut done_1 = block(async {
            let is_job_running = world.look_up("cron.scheduler:is_job_running").await?;
            return Ok(Flow::Return(
                world
                    .call(&is_job_running, "__call__", Args::new([job_id.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Cron running-set liveness check failed for job %r; keeping the entry to avoid deleting a possibly live one-shot run"), job_id.clone()]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_jobs_lock_file`
fn jobs_lock_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &world
                .get(
                    &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                    "cron_dir",
                )
                .await?,
            &text(".jobs.lock"),
        )
        .await
    })
}

/// `cron.jobs:_acquire_flock`
fn acquire_flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_fd = locals.shared("lock_fd");
        let timeout = locals.take("timeout");
        if !world.look_up("fcntl").await?.is_none() {
            let try_flock = world.closure(
                "cron.jobs:_acquire_flock.<locals>._try_flock",
                &[],
                acquire_flock_try_flock,
                vec![],
                &[("lock_fd", &lock_fd)],
            );
            return call(
                world,
                "cron.jobs:poll_until",
                Args::new([try_flock.clone(), timeout.clone(), Val::Float(0.1)]),
            )
            .await;
        }
        if !world.look_up("cron.jobs:msvcrt").await?.is_none() {
            world
                .call(
                    &world.look_up("cron.jobs:msvcrt").await?,
                    "locking",
                    Args::new([
                        world
                            .call(&lock_fd.get(), "fileno", Args::default())
                            .await?,
                        world
                            .get(&world.look_up("cron.jobs:msvcrt").await?, "LK_LOCK")
                            .await?,
                        Val::Int(1),
                    ]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_acquire_flock.<locals>._try_flock`
fn acquire_flock_try_flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_fd = locals.shared("lock_fd");
        let mut done_1 = block(async {
            call(
                world,
                "fcntl:flock",
                Args::new([
                    lock_fd.get(),
                    op(
                        world,
                        Op::Or,
                        &world.look_up("fcntl:LOCK_EX").await?,
                        &world.look_up("fcntl:LOCK_NB").await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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

/// `cron.jobs:_release_flock`
fn release_flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_fd = locals.take("lock_fd");
        let mut done_1 = block(async {
            if !world.look_up("fcntl").await?.is_none() {
                call(
                    world,
                    "fcntl:flock",
                    Args::new([lock_fd.clone(), world.look_up("fcntl:LOCK_UN").await?]),
                )
                .await?;
            } else if !world.look_up("cron.jobs:msvcrt").await?.is_none() {
                world
                    .call(
                        &world.look_up("cron.jobs:msvcrt").await?,
                        "locking",
                        Args::new([
                            world.call(&lock_fd, "fileno", Args::default()).await?,
                            world
                                .get(&world.look_up("cron.jobs:msvcrt").await?, "LK_UNLCK")
                                .await?,
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        block(async {
            world.call(&lock_fd, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_jobs_lock`
fn jobs_lock(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let depth = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("cron.jobs:_jobs_lock_state").await?,
                text("depth"),
                Val::Int(0),
            ]),
        )
        .await?;
        if world.is_true(&depth).await? {
            let new_1 = op(world, Op::Add, &depth, &Val::Int(1)).await?;
            world
                .set(
                    &world.look_up("cron.jobs:_jobs_lock_state").await?,
                    "depth",
                    new_1,
                )
                .await?;
            let done_2 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let own_4 = world.look_up("cron.jobs:_jobs_lock_state").await?;
                let new = change(
                    world,
                    Op::Sub,
                    &world.get(&own_4, "depth").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_4, "depth", new).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_2?;
            return Ok(Val::None);
        }
        let scope_5 = world.look_up("cron.jobs:_jobs_file_lock").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
let new_7 = Val::Int(1);
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "depth", new_7).await?;
let new_8 = Val::None;
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "load_stamp", new_8).await?;
let mut lock_fd = Val::None;
let done_9 = block(async {
let mut done_10 = block(async {
call(world, "cron.jobs:ensure_dirs", Args::default()).await?;
lock_fd = call(world, "builtins:open", Args::new([call(world, "cron.jobs:_jobs_lock_file", Args::default()).await?, text("a+")]).with("encoding", text("utf-8-sig"))).await?;
world.call(&lock_fd, "seek", Args::new([Val::Int(0)])).await?;
if matches!(call(world, "cron.jobs:_acquire_flock", Args::new([lock_fd.clone(), world.look_up("cron.jobs:_JOBS_LOCK_TIMEOUT_SECONDS").await?])).await?, Val::Bool(false)) {
world.call(&world.look_up("cron.jobs:logger").await?, "error", Args::new([text("Timed out after %.0fs waiting for the cron jobs lock (%s) — another process is holding it. Proceeding with in-process locking only so the scheduler stays alive (#60703)."), world.look_up("cron.jobs:_JOBS_LOCK_TIMEOUT_SECONDS").await?, call(world, "cron.jobs:_jobs_lock_file", Args::default()).await?])).await?;
let scope_11 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_11).await?;
let done_12 = block(async {
world.call(&lock_fd, "close", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_11, done_12).await?;
lock_fd = Val::None;
}
Ok(Flow::Next)
}).await;
if let Err(error_13) = &done_10 {
let error_13 = error_13.clone();
if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
let e = Val::from(error_13.clone());
done_10 = block(async {
world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("jobs.json cross-process lock unavailable (%s); proceeding with in-process lock only"), e.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
done_10?;
let done_14 = block(async {
locals.give(Val::None).await?;
Ok(Flow::Next)
}).await;
block(async {
if !lock_fd.is_none() {
call(world, "cron.jobs:_release_flock", Args::new([lock_fd.clone()])).await?;
}
Ok(Flow::Next)
}).await?;
done_14?;
Ok(Flow::Next)
}).await;
block(async {
let new_17 = Val::Int(0);
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "depth", new_17).await?;
let new_18 = Val::None;
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "load_stamp", new_18).await?;
Ok(Flow::Next)
}).await?;
done_9?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_5, done_6).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_fire_job_lock`
fn fire_job_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let cron_dir = world
            .get(
                &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                "cron_dir",
            )
            .await?;
        let lock_key = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.call(&cron_dir, "resolve", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("::");
            shown_1 += &shown(world, &job_id, ' ', "").await?;
            Val::from(shown_1)
        };
        let mut local_lock = Val::None;
        let scope_2 = world.look_up("cron.jobs:_fire_fence_locks_guard").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            local_lock = world
                .call(
                    &world.look_up("cron.jobs:_fire_fence_locks").await?,
                    "setdefault",
                    Args::new([
                        lock_key.clone(),
                        call(world, "threading:RLock", Args::default()).await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &local_lock,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            world
                                .look_up("cron.jobs:_JOBS_LOCK_TIMEOUT_SECONDS")
                                .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.look_up("cron.jobs:logger").await?,
                    "error",
                    Args::new([
                        text("Timed out waiting for local fire fence %s; failing closed"),
                        lock_key.clone(),
                    ]),
                )
                .await?;
            locals.give(Val::Bool(false)).await?;
            return Ok(Val::None);
        }
        let held_locks = world
            .call(
                &world
                    .get(
                        &world.look_up("cron.jobs:_fire_fence_lock_state").await?,
                        "__dict__",
                    )
                    .await?,
                "setdefault",
                Args::new([text("held"), NewDict::default().done()]),
            )
            .await?;
        if contains(world, &held_locks, &lock_key).await? {
            let done_4 = block(async {
                locals
                    .give(item(world, &held_locks, &lock_key).await?)
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world.call(&local_lock, "release", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_4?;
            return Ok(Val::None);
        }
        let done_6 = block(async {
            call(world, "cron.jobs:ensure_dirs", Args::default()).await?;
            let lock_path = op(world, Op::Div, &cron_dir, &{
                let mut shown_7 = String::new();
                shown_7.push_str(".fire-");
                shown_7 += &shown(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "uuid:uuid5",
                                Args::new([
                                    world.look_up("uuid:NAMESPACE_URL").await?,
                                    lock_key.clone(),
                                ]),
                            )
                            .await?,
                            "hex",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(".lock");
                Val::from(shown_7)
            })
            .await?;
            let mut lock_fd = Val::None;
            let mut acquired = Val::Bool(false);
            let mut done_8 = block(async {
                lock_fd = call(
                    world,
                    "builtins:open",
                    Args::new([lock_path.clone(), text("a+")]).with("encoding", text("utf-8")),
                )
                .await?;
                world
                    .call(&lock_fd, "seek", Args::new([Val::Int(0)]))
                    .await?;
                let result = call(
                    world,
                    "cron.jobs:_acquire_flock",
                    Args::new([
                        lock_fd.clone(),
                        world
                            .look_up("cron.jobs:_JOBS_LOCK_TIMEOUT_SECONDS")
                            .await?,
                    ]),
                )
                .await?;
                if result.is_none() {
                    world
                        .call(
                            &world.look_up("cron.jobs:logger").await?,
                            "error",
                            Args::new([text("No cross-process lock backend for cron fire fence")]),
                        )
                        .await?;
                } else if !world.is_true(&result).await? {
                    world
                        .call(
                            &world.look_up("cron.jobs:logger").await?,
                            "error",
                            Args::new([
                                text("Timed out waiting for fire fence %s; failing closed"),
                                lock_path.clone(),
                            ]),
                        )
                        .await?;
                }
                acquired = call(world, "builtins:bool", Args::new([result.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:logger").await?,
                                "error",
                                Args::new([
                                    text("Cron fire fence unavailable for %s: %s"),
                                    job_id.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_8?;
            put_item(world, &held_locks, &lock_key, acquired.clone()).await?;
            let done_10 = block(async {
                locals.give(acquired.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world
                    .call(&held_locks, "pop", Args::new([lock_key.clone(), Val::None]))
                    .await?;
                if !lock_fd.is_none() {
                    if world.is_true(&acquired).await? {
                        call(
                            world,
                            "cron.jobs:_release_flock",
                            Args::new([lock_fd.clone()]),
                        )
                        .await?;
                    } else {
                        world.call(&lock_fd, "close", Args::default()).await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await?;
            done_10?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&local_lock, "release", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_6?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_under_fire_fence`
fn under_fire_fence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let fn_ = locals.take("fn");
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
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return(
                world.call(&fn_, "__call__", Args::default()).await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_job_output_dir`
fn job_output_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = job_id.clone();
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
            .await?;
        if !world.is_true(&text_).await?
            || (contains(
                world,
                &set(world, vec![text("."), text("..")]).await?,
                &text_,
            )
            .await?)
            || (contains(world, &text_, &text("/")).await?)
            || (contains(world, &text_, &text("\\")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &call(world, "cron.jobs:Path", Args::new([text_.clone()])).await?,
                            "is_absolute",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .get(
                            &call(world, "cron.jobs:Path", Args::new([text_.clone()])).await?,
                            "drive",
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
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Invalid cron job id for output path: ");
                        shown_2 += &shown(world, &job_id, 'r', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Div,
            &world
                .get(
                    &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                    "output_dir",
                )
                .await?,
            &text_,
        )
        .await
    })
}

/// `cron.jobs:_normalize_skill_list`
fn normalize_skill_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill = locals.take("skill");
        let skills = locals.take("skills");
        let mut raw_items = Val::None;
        if skills.is_none() {
            raw_items = if world.is_true(&skill).await? {
                list(vec![skill.clone()])
            } else {
                list(vec![])
            };
        } else if world
            .is_instance(&skills, &world.name("builtins:str")?)
            .await?
        {
            raw_items = list(vec![skills.clone()]);
        } else {
            raw_items = call(world, "builtins:list", Args::new([skills.clone()])).await?;
        }
        let normalized = list(vec![]);
        let mut each_1 = Each::of(world, &raw_items).await?;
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

/// `cron.jobs:_apply_skill_fields`
fn apply_skill_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let normalized = call(world, "builtins:dict", Args::new([job.clone()])).await?;
        let skills = call(
            world,
            "cron.jobs:_normalize_skill_list",
            Args::new([
                world
                    .call(&normalized, "get", Args::new([text("skill")]))
                    .await?,
                world
                    .call(&normalized, "get", Args::new([text("skills")]))
                    .await?,
            ]),
        )
        .await?;
        put_item(world, &normalized, &text("skills"), skills.clone()).await?;
        put_item(
            world,
            &normalized,
            &text("skill"),
            if world.is_true(&skills).await? {
                item(world, &skills, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
        .await?;
        Ok(normalized.clone())
    })
}

/// `cron.jobs:_coerce_job_text`
fn coerce_job_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let fallback = locals.take("fallback");
        Ok(if value.is_none() {
            fallback.clone()
        } else {
            call(world, "builtins:str", Args::new([value.clone()])).await?
        })
    })
}

/// `cron.jobs:_schedule_display_for_job`
fn schedule_display_for_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let display = world
            .call(
                &call(
                    world,
                    "cron.jobs:_coerce_job_text",
                    Args::new([world
                        .call(&job, "get", Args::new([text("schedule_display")]))
                        .await?]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&display).await? {
            return Ok(display.clone());
        }
        let schedule = world
            .call(&job, "get", Args::new([text("schedule")]))
            .await?;
        if world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &Val::tuple([text("display"), text("value"), text("expr"), text("run_at")]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                let text_ = world
                    .call(
                        &call(
                            world,
                            "cron.jobs:_coerce_job_text",
                            Args::new([world
                                .call(&schedule, "get", Args::new([key.clone()]))
                                .await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&text_).await? {
                    return Ok(text_.clone());
                }
            }
        } else if !schedule.is_none() {
            return call(world, "builtins:str", Args::new([schedule.clone()])).await;
        }
        Ok(text("?"))
    })
}

/// `cron.jobs:_normalize_job_record`
fn normalize_job_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let normalized = call(
            world,
            "cron.jobs:_apply_skill_fields",
            Args::new([job.clone()]),
        )
        .await?;
        let value_1 = call(
            world,
            "cron.jobs:_coerce_job_text",
            Args::new([
                world
                    .call(&normalized, "get", Args::new([text("id")]))
                    .await?,
                text("unknown"),
            ]),
        )
        .await?;
        let job_id = value_1.clone();
        put_item(world, &normalized, &text("id"), value_1.clone()).await?;
        let value_2 = call(
            world,
            "cron.jobs:_coerce_job_text",
            Args::new([world
                .call(&normalized, "get", Args::new([text("prompt")]))
                .await?]),
        )
        .await?;
        let prompt = value_2.clone();
        put_item(world, &normalized, &text("prompt"), value_2.clone()).await?;
        let mut name = world
            .call(
                &call(
                    world,
                    "cron.jobs:_coerce_job_text",
                    Args::new([world
                        .call(&normalized, "get", Args::new([text("name")]))
                        .await?]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            let label_source = {
                let first_6 = prompt.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    {
                        let first_5 = if world
                            .is_true(
                                &world
                                    .call(&normalized, "get", Args::new([text("skills")]))
                                    .await?,
                            )
                            .await?
                        {
                            item(
                                world,
                                &item(world, &normalized, &text("skills")).await?,
                                &Val::Int(0),
                            )
                            .await?
                        } else {
                            text("")
                        };
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            {
                                let first_4 = world
                                    .call(
                                        &call(
                                            world,
                                            "cron.jobs:_coerce_job_text",
                                            Args::new([world
                                                .call(
                                                    &normalized,
                                                    "get",
                                                    Args::new([text("script")]),
                                                )
                                                .await?]),
                                        )
                                        .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    {
                                        let first_3 = job_id.clone();
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            text("cron job")
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            };
            name = {
                let first_7 = world
                    .call(
                        &item(
                            world,
                            &label_source,
                            &slice(world, Val::None, Val::Int(50), Val::None).await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    text("cron job")
                }
            };
        }
        put_item(world, &normalized, &text("name"), name.clone()).await?;
        put_item(
            world,
            &normalized,
            &text("schedule_display"),
            call(
                world,
                "cron.jobs:_schedule_display_for_job",
                Args::new([normalized.clone()]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &normalized,
            &text("state"),
            call(
                world,
                "cron.jobs:effective_job_state",
                Args::new([normalized.clone()]),
            )
            .await?,
        )
        .await?;
        Ok(normalized.clone())
    })
}

/// `cron.jobs:_has_pause_marker`
fn has_pause_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "cron.jobs:_coerce_job_text",
                                Args::new([world
                                    .call(&job, "get", Args::new([text("state")]))
                                    .await?]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text("paused"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&job, "get", Args::new([text("paused_at")]))
                        .await?]),
                )
                .await?
            }
        })
    })
}

/// `cron.jobs:_is_recoverable_error_job`
fn is_recoverable_error_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(Val::Bool(
            (equal(
                world,
                &world.call(&job, "get", Args::new([text("state")])).await?,
                &text("error"),
            )
            .await?)
                && (contains(
                    world,
                    &set(world, vec![text("cron"), text("interval")]).await?,
                    &world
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
                        .await?,
                )
                .await?),
        ))
    })
}

/// `cron.jobs:_secure_dir`
fn secure_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let shared_secure_dir = world.look_up("hermes_cli.config:_secure_dir").await?;
        world
            .call(&shared_secure_dir, "__call__", Args::new([path.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_secure_file`
fn secure_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let shared_secure_file = world.look_up("hermes_cli.config:_secure_file").await?;
        world
            .call(&shared_secure_file, "__call__", Args::new([path.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_preserve_file_ownership`
fn preserve_file_ownership(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let before = locals.take("before");
        if before.is_none()
            || (!equal(world, &world.look_up("os:name").await?, &text("posix")).await?)
        {
            return Ok(Val::None);
        }
        let geteuid = call(
            world,
            "builtins:getattr",
            Args::new([world.look_up("os").await?, text("geteuid"), Val::None]),
        )
        .await?;
        let getegid = call(
            world,
            "builtins:getattr",
            Args::new([world.look_up("os").await?, text("getegid"), Val::None]),
        )
        .await?;
        if geteuid.is_none() || getegid.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let euid = world.call(&geteuid, "__call__", Args::default()).await?;
            if (!equal(world, &euid, &Val::Int(0)).await?)
                || (equal(
                    world,
                    &Val::tuple([
                        world.get(&before, "st_uid").await?,
                        world.get(&before, "st_gid").await?,
                    ]),
                    &Val::tuple([
                        euid.clone(),
                        world.call(&getegid, "__call__", Args::default()).await?,
                    ]),
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            call(
                world,
                "os:chown",
                Args::new([
                    path.clone(),
                    world.get(&before, "st_uid").await?,
                    world.get(&before, "st_gid").await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Could not restore ownership of %s to uid=%s gid=%s after rewrite: %s — if the gateway runs as a different user, its cron ticker may now be locked out (see issue #68483)."), path.clone(), world.get(&before, "st_uid").await?, world.get(&before, "st_gid").await?, e.clone()])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_is_named_profile_path`
fn is_named_profile_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:RuntimeError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world
                    .get(
                        &world.call(&path, "resolve", Args::default()).await?,
                        "parts",
                    )
                    .await?,
                &text("profiles"),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            contains(world, &world.get(&path, "parts").await?, &text("profiles")).await?,
        ))
    })
}

/// `cron.jobs:_ensure_cron_dir`
fn ensure_cron_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_is_named_profile_path",
                    Args::new([cron_dir.clone()]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &cron_dir,
                    "mkdir",
                    Args::default().with("exist_ok", Val::Bool(true)),
                )
                .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &cron_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_parse_clock_time`
fn parse_clock_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let t = world
            .call(
                &world
                    .call(
                        &world.call(&text_, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text(" "), text("")]),
            )
            .await?;
        if !world.is_true(&t).await? {
            return Ok(Val::None);
        }
        if contains(world, &Val::tuple([text("noon"), text("midday")]), &t).await? {
            return Ok(Val::tuple([Val::Int(12), Val::Int(0)]));
        }
        if equal(world, &t, &text("midnight")).await? {
            return Ok(Val::tuple([Val::Int(0), Val::Int(0)]));
        }
        let match_ = call(
            world,
            "re:match",
            Args::new([text("^(\\d{1,2})(?::(\\d{2}))?(am|pm)?$"), t.clone()]),
        )
        .await?;
        if !world.is_true(&match_).await? {
            return Ok(Val::None);
        }
        let mut hour = call(
            world,
            "builtins:int",
            Args::new([world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?]),
        )
        .await?;
        let minute = call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = world
                    .call(&match_, "group", Args::new([Val::Int(2)]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        let meridiem = world
            .call(&match_, "group", Args::new([Val::Int(3)]))
            .await?;
        if world.is_true(&meridiem).await? {
            if !('compare: {
                let side_4 = Val::Int(1);
                let side_2 = hour.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = Val::Int(12);
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) {
                return Ok(Val::None);
            }
            hour = op(
                world,
                Op::Add,
                &op(world, Op::Mod, &hour, &Val::Int(12)).await?,
                &if equal(world, &meridiem, &text("pm")).await? {
                    Val::Int(12)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
        }
        if (ordered(world, &hour, &Val::Int(23), std::cmp::Ordering::is_gt).await?)
            || (ordered(world, &minute, &Val::Int(59), std::cmp::Ordering::is_gt).await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([hour.clone(), minute.clone()]))
    })
}

/// `cron.jobs:_natural_every_to_cron`
fn natural_every_to_cron(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rest = locals.take("rest");
        let tokens = world
            .call(
                &world
                    .call(
                        &world.call(&rest, "lower", Args::default()).await?,
                        "replace",
                        Args::new([text(","), text(" ")]),
                    )
                    .await?,
                "split",
                Args::default(),
            )
            .await?;
        if !world.is_true(&tokens).await? {
            return Ok(Val::None);
        }
        let mut dow = world
            .call(
                &world.look_up("cron.jobs:_DAYSPEC_TO_CRON_DOW").await?,
                "get",
                Args::new([item(world, &tokens, &Val::Int(0)).await?]),
            )
            .await?;
        let mut idx = Val::Int(1);
        if dow.is_none() {
            let days = list(vec![]);
            idx = call(world, "builtins:len", Args::new([tokens.clone()])).await?;
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([tokens.clone()])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let i = part_3;
                let tok = part_4;
                if equal(world, &tok, &text("and")).await? {
                    continue;
                }
                let mapped = world
                    .call(
                        &world.look_up("cron.jobs:_WEEKDAY_TO_CRON_DOW").await?,
                        "get",
                        Args::new([tok.clone()]),
                    )
                    .await?;
                if mapped.is_none() {
                    idx = i.clone();
                    break;
                }
                if !contains(world, &days, &mapped).await? {
                    world
                        .call(&days, "append", Args::new([mapped.clone()]))
                        .await?;
                }
            }
            if !world.is_true(&days).await? {
                return Ok(Val::None);
            }
            dow = world
                .call(&text(","), "join", Args::new([days.clone()]))
                .await?;
        }
        let mut time_tokens = item(
            world,
            &tokens,
            &slice(world, idx.clone(), Val::None, Val::None).await?,
        )
        .await?;
        if world.is_true(&time_tokens).await?
            && (equal(
                world,
                &item(world, &time_tokens, &Val::Int(0)).await?,
                &text("at"),
            )
            .await?)
        {
            time_tokens = item(
                world,
                &time_tokens,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if !world.is_true(&time_tokens).await? {
            return Ok(Val::None);
        }
        let parsed = call(
            world,
            "cron.jobs:_parse_clock_time",
            Args::new([world
                .call(&text(" "), "join", Args::new([time_tokens.clone()]))
                .await?]),
        )
        .await?;
        if parsed.is_none() {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(world, &parsed).await?;
        let hour = part_5;
        let minute = part_6;
        Ok({
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &minute, ' ', "").await?;
            shown_7.push_str(" ");
            shown_7 += &shown(world, &hour, ' ', "").await?;
            shown_7.push_str(" * * ");
            shown_7 += &shown(world, &dow, ' ', "").await?;
            Val::from(shown_7)
        })
    })
}

/// `cron.jobs:_cron_schedule`
fn cron_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expr = locals.take("expr");
        let display = locals.take("display");
        let missing_croniter = locals.take("missing_croniter");
        let invalid_label = locals.take("invalid_label");
        if !(world
            .is_true(&call(world, "cron.jobs:_ensure_croniter", Args::default()).await?)
            .await?)
            || (world.look_up("cron.jobs:croniter").await?.is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &missing_croniter, ' ', "").await?;
                        shown_1.push_str(" Install with: pip install croniter");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut done_2 = block(async {
            call(world, "cron.jobs:croniter", Args::new([expr.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Invalid ");
                                shown_4 += &shown(world, &invalid_label, ' ', "").await?;
                                shown_4.push_str(" '");
                                shown_4 += &shown(world, &display, ' ', "").await?;
                                shown_4.push_str("': ");
                                shown_4 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_2?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("kind"), text("cron"));
            new_5.put(text("expr"), expr.clone());
            new_5.put(text("display"), display.clone());
            new_5.done()
        })
    })
}

/// `cron.jobs:_interval_schedule`
fn interval_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let minutes = locals.take("minutes");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("kind"), text("interval"));
            new_1.put(text("minutes"), minutes.clone());
            new_1.put(text("display"), {
                let mut shown_2 = String::new();
                shown_2.push_str("every ");
                shown_2 += &shown(world, &minutes, ' ', "").await?;
                shown_2.push_str("m");
                Val::from(shown_2)
            });
            new_1.done()
        })
    })
}

/// `cron.jobs:_ensure_aware`
fn ensure_aware(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        let mut target_tz = locals.take("target_tz");
        target_tz = {
            let first_1 = target_tz.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .get(
                        &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                        "tzinfo",
                    )
                    .await?
            }
        };
        if world.get(&dt, "tzinfo").await?.is_none() {
            return world
                .call(
                    &world
                        .call(
                            &dt,
                            "replace",
                            Args::default().with(
                                "tzinfo",
                                world
                                    .get(
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &world
                                                            .look_up("cron.jobs:datetime")
                                                            .await?,
                                                        "now",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                "astimezone",
                                                Args::default(),
                                            )
                                            .await?,
                                        "tzinfo",
                                    )
                                    .await?,
                            ),
                        )
                        .await?,
                    "astimezone",
                    Args::new([target_tz.clone()]),
                )
                .await;
        }
        world
            .call(&dt, "astimezone", Args::new([target_tz.clone()]))
            .await
    })
}

/// `cron.jobs:_elapsed_seconds`
fn elapsed_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let later = locals.take("later");
        let earlier = locals.take("earlier");
        world
            .call(
                &op(
                    world,
                    Op::Sub,
                    &world
                        .call(
                            &later,
                            "astimezone",
                            Args::new([world.look_up("cron.jobs:UTC").await?]),
                        )
                        .await?,
                    &world
                        .call(
                            &earlier,
                            "astimezone",
                            Args::new([world.look_up("cron.jobs:UTC").await?]),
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

/// `cron.jobs:_instant_after`
fn instant_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &left,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                &world
                    .call(
                        &right,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_instant_at_or_before`
fn instant_at_or_before(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &left,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                &world
                    .call(
                        &right,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_instant_before`
fn instant_before(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &left,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                &world
                    .call(
                        &right,
                        "astimezone",
                        Args::new([world.look_up("cron.jobs:UTC").await?]),
                    )
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_seconds_after`
fn seconds_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        let seconds = locals.take("seconds");
        world
            .call(
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &dt,
                            "astimezone",
                            Args::new([world.look_up("cron.jobs:UTC").await?]),
                        )
                        .await?,
                    &call(
                        world,
                        "cron.jobs:timedelta",
                        Args::default().with("seconds", seconds.clone()),
                    )
                    .await?,
                )
                .await?,
                "astimezone",
                Args::new([world.get(&dt, "tzinfo").await?]),
            )
            .await
    })
}

/// `cron.jobs:_parse_aware`
fn parse_aware(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let zone = locals.take("zone");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "cron.jobs:_ensure_aware",
                    Args::new([
                        world
                            .call(
                                &world.look_up("cron.jobs:datetime").await?,
                                "fromisoformat",
                                Args::new([value.clone()]),
                            )
                            .await?,
                        zone.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.jobs:_timezone_offset_mismatch`
fn timezone_offset_mismatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored = locals.take("stored");
        let current = locals.take("current");
        if (world.get(&stored, "tzinfo").await?.is_none())
            || (world.get(&current, "tzinfo").await?.is_none())
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !equal(
                world,
                &world.call(&stored, "utcoffset", Args::default()).await?,
                &world.call(&current, "utcoffset", Args::default()).await?,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_stored_wall_clock_is_future`
fn stored_wall_clock_is_future(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored = locals.take("stored");
        let current = locals.take("current");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &stored,
                        "replace",
                        Args::default().with("tzinfo", Val::None),
                    )
                    .await?,
                &world
                    .call(
                        &current,
                        "replace",
                        Args::default().with("tzinfo", Val::None),
                    )
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_recoverable_oneshot_run_at`
fn recoverable_oneshot_run_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let now = locals.take("now");
        let last_run_at = locals.take("last_run_at");
        let zone = locals.take("zone");
        if !(world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&schedule, "get", Args::new([text("kind")]))
                    .await?,
                &text("once"),
            )
            .await?)
            || world.is_true(&last_run_at).await?
        {
            return Ok(Val::None);
        }
        let run_at = world
            .call(&schedule, "get", Args::new([text("run_at")]))
            .await?;
        let run_at_dt = if world.is_true(&run_at).await? {
            world
                .call(
                    &world.look_up("cron.jobs:jobs_time").await?,
                    "oneshot_instant",
                    Args::new([run_at.clone(), zone.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if !run_at_dt.is_none()
            && (ordered(
                world,
                &call(
                    world,
                    "cron.jobs:_elapsed_seconds",
                    Args::new([now.clone(), run_at_dt.clone()]),
                )
                .await?,
                &world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(run_at.clone());
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_compute_grace_seconds`
fn compute_grace_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let grace_minutes = locals.take("grace_minutes");
        let override_ = world
            .call(
                &world.look_up("cron.jobs:jobs_time").await?,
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
                    world.look_up("cron.jobs:_MIN_GRACE_SECONDS").await?,
                ]),
            )
            .await;
        }
        let period_seconds = call(
            world,
            "cron.jobs:_schedule_cadence_seconds",
            Args::new([schedule.clone()]),
        )
        .await?;
        if !world.is_true(&period_seconds).await? {
            return world.look_up("cron.jobs:_MIN_GRACE_SECONDS").await;
        }
        call(
            world,
            "builtins:max",
            Args::new([
                world.look_up("cron.jobs:_MIN_GRACE_SECONDS").await?,
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(
                            world,
                            Op::Floor,
                            &call(world, "builtins:int", Args::new([period_seconds.clone()]))
                                .await?,
                            &Val::Int(2),
                        )
                        .await?,
                        world.look_up("cron.jobs:_MAX_GRACE_SECONDS").await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `cron.jobs:_classify_dispatch_lateness`
fn classify_dispatch_lateness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lateness_seconds = locals.take("lateness_seconds");
        let grace_seconds = locals.take("grace_seconds");
        if ordered(
            world,
            &lateness_seconds,
            &grace_seconds,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(text("catch_up"));
        }
        if ordered(
            world,
            &lateness_seconds,
            &world
                .look_up("cron.jobs:_LATE_DISPATCH_TOLERANCE_SECONDS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(text("late"));
        }
        Ok(text("on_time"))
    })
}

/// `cron.jobs:_job_is_stale_error_recurring`
fn job_is_stale_error_recurring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let schedule = locals.take("schedule");
        let now = locals.take("now");
        if !equal(
            world,
            &world
                .call(&job, "get", Args::new([text("last_status")]))
                .await?,
            &text("error"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let hold_active = world.look_up("cron.quota_hold:hold_active").await?;
        if world
            .is_true(
                &world
                    .call(
                        &hold_active,
                        "__call__",
                        Args::new([job.clone(), now.clone()]),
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
                    "cron.jobs:_job_running_in_this_process",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world.call(&job, "get", Args::new([text("id")])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?]),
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
            return Ok(Val::Bool(false));
        }
        let last_run = world
            .call(&job, "get", Args::new([text("last_run_at")]))
            .await?;
        let mut last_run_dt = if world.is_true(&last_run).await? {
            call(
                world,
                "cron.jobs:_parse_aware",
                Args::new([last_run.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if last_run_dt.is_none() {
            return Ok(Val::Bool(false));
        }
        let resumed = world
            .call(
                &job,
                "get",
                Args::new([world.look_up("cron.jobs:SKIP_MISSED_RESUMED_AT").await?]),
            )
            .await?;
        let resumed_dt = if world.is_true(&resumed).await? {
            call(
                world,
                "cron.jobs:_parse_aware",
                Args::new([resumed.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !resumed_dt.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_instant_after",
                        Args::new([resumed_dt.clone(), last_run_dt.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            last_run_dt = resumed_dt.clone();
        }
        let age_seconds = call(
            world,
            "cron.jobs:_elapsed_seconds",
            Args::new([now.clone(), last_run_dt.clone()]),
        )
        .await?;
        if ordered(world, &age_seconds, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
            return Ok(Val::Bool(false));
        }
        let grace = call(
            world,
            "cron.jobs:_compute_grace_seconds",
            Args::new([schedule.clone()]),
        )
        .await?;
        let mut cadence_seconds = call(
            world,
            "cron.jobs:_schedule_cadence_seconds",
            Args::new([schedule.clone()]),
        )
        .await?;
        if cadence_seconds.is_none() {
            cadence_seconds = grace.clone();
        }
        Ok(Val::Bool(
            ordered(
                world,
                &age_seconds,
                &op(world, Op::Add, &cadence_seconds, &grace).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `cron.jobs:_schedule_cadence_seconds`
fn schedule_cadence_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        if !(world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let kind = world
            .call(&schedule, "get", Args::new([text("kind")]))
            .await?;
        if equal(world, &kind, &text("interval")).await? {
            let minutes = world
                .call(&schedule, "get", Args::new([text("minutes")]))
                .await?;
            let mut done_1 = block(async {
                return Ok(Flow::Return(if world.is_true(&minutes).await? {
                    op(
                        world,
                        Op::Mul,
                        &call(world, "builtins:float", Args::new([minutes.clone()])).await?,
                        &Val::Float(60.0),
                    )
                    .await?
                } else {
                    Val::None
                }));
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
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if (!equal(world, &kind, &text("cron")).await?)
            || !(world
                .is_true(&call(world, "cron.jobs:_ensure_croniter", Args::default()).await?)
                .await?)
            || (world.look_up("cron.jobs:croniter").await?.is_none())
        {
            return Ok(Val::None);
        }
        let expr = world
            .call(&schedule, "get", Args::new([text("expr")]))
            .await?;
        if !world.is_true(&expr).await? {
            return Ok(Val::None);
        }
        if contains(
            world,
            &world.look_up("cron.jobs:_cron_cadence_cache").await?,
            &expr,
        )
        .await?
        {
            return item(
                world,
                &world.look_up("cron.jobs:_cron_cadence_cache").await?,
                &expr,
            )
            .await;
        }
        let mut result = Val::None;
        let mut done_3 = block(async {
            let it = call(
                world,
                "cron.jobs:croniter",
                Args::new([
                    expr.clone(),
                    call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                ]),
            )
            .await?;
            let first = world
                .call(
                    &it,
                    "get_next",
                    Args::new([world.look_up("cron.jobs:datetime").await?]),
                )
                .await?;
            let gap = world
                .call(
                    &op(
                        world,
                        Op::Sub,
                        &world
                            .call(
                                &it,
                                "get_next",
                                Args::new([world.look_up("cron.jobs:datetime").await?]),
                            )
                            .await?,
                        &first,
                    )
                    .await?,
                    "total_seconds",
                    Args::default(),
                )
                .await?;
            result = if ordered(world, &gap, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                gap.clone()
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    result = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.look_up("cron.jobs:_cron_cadence_cache").await?]),
            )
            .await?,
            &Val::Int(256),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("cron.jobs:_cron_cadence_cache").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
        }
        let new_5 = result.clone();
        put_item(
            world,
            &world.look_up("cron.jobs:_cron_cadence_cache").await?,
            &expr,
            new_5,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `cron.jobs:_append_telemetry_record`
fn append_telemetry_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let filename = locals.take("filename");
        let entry = locals.take("entry");
        let recent = locals.take("recent");
        world
            .call(&recent, "append", Args::new([entry.clone()]))
            .await?;
        remove_item(
            world,
            &recent,
            &slice(
                world,
                Val::None,
                negative(
                    world,
                    &world.look_up("cron.jobs:_TELEMETRY_RECENT_HISTORY").await?,
                )
                .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let mut done_1 = block(async {
            let path = op(
                world,
                Op::Div,
                &world
                    .get(
                        &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                        "cron_dir",
                    )
                    .await?,
                &filename,
            )
            .await?;
            call(
                world,
                "cron.jobs:_ensure_cron_dir",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("a")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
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
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.jobs:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not append %s record: %s"),
                                filename.clone(),
                                exc.clone(),
                            ]),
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

/// `cron.jobs:_record_persisted_error_recovery`
fn record_persisted_error_recovery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let previous_next_run = locals.take("previous_next_run");
        let entry = {
            let new_1 = NewDict::default();
            new_1.put(
                text("job_id"),
                world.call(&job, "get", Args::new([text("id")])).await?,
            );
            new_1.put(text("name"), {
                let first_2 = world.call(&job, "get", Args::new([text("name")])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world.call(&job, "get", Args::new([text("id")])).await?
                }
            });
            new_1.put(text("previous_next_run_at"), previous_next_run.clone());
            new_1.put(
                text("rearmed_at"),
                world
                    .call(
                        &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        put_global(
            world,
            "cron.jobs",
            "_persisted_error_recoveries",
            change(
                world,
                Op::Add,
                &world
                    .look_up("cron.jobs:_persisted_error_recoveries")
                    .await?,
                &Val::Int(1),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "cron.jobs:_append_telemetry_record",
            Args::new([
                text("persisted_error_recoveries.jsonl"),
                entry.clone(),
                world
                    .look_up("cron.jobs:_persisted_error_recoveries_recent")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_cron_next_run_matches_expr`
fn cron_next_run_matches_expr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let next_run_dt = locals.take("next_run_dt");
        if !equal(
            world,
            &world
                .call(&schedule, "get", Args::new([text("kind")]))
                .await?,
            &text("cron"),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let expr = world
            .call(&schedule, "get", Args::new([text("expr")]))
            .await?;
        if !world.is_true(&expr).await?
            || !(world
                .is_true(&call(world, "cron.jobs:_ensure_croniter", Args::default()).await?)
                .await?)
            || (world.look_up("cron.jobs:croniter").await?.is_none())
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let prev = world
                .call(
                    &call(
                        world,
                        "cron.jobs:croniter",
                        Args::new([
                            call(world, "builtins:str", Args::new([expr.clone()])).await?,
                            op(
                                world,
                                Op::Add,
                                &next_run_dt,
                                &call(
                                    world,
                                    "cron.jobs:timedelta",
                                    Args::default().with("seconds", Val::Int(1)),
                                )
                                .await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    "get_prev",
                    Args::new([world.look_up("cron.jobs:datetime").await?]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([world
                            .call(
                                &op(world, Op::Sub, &prev, &next_run_dt).await?,
                                "total_seconds",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                    &Val::Float(1.0),
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `cron.jobs:_classify_stale_cron_next_run`
fn classify_stale_cron_next_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let raw_next_run_dt = locals.take("raw_next_run_dt");
        let next_run_dt = locals.take("next_run_dt");
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_cron_next_run_matches_expr",
                    Args::new([schedule.clone(), next_run_dt.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world.look_up("cron.jobs:STALE_CRON_MATCH").await;
        }
        let wall_clock_shifted = Val::Bool(
            !equal(
                world,
                &world
                    .call(
                        &raw_next_run_dt,
                        "replace",
                        Args::default().with("tzinfo", Val::None),
                    )
                    .await?,
                &world
                    .call(
                        &next_run_dt,
                        "replace",
                        Args::default().with("tzinfo", Val::None),
                    )
                    .await?,
            )
            .await?,
        );
        if world.is_true(&wall_clock_shifted).await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_cron_next_run_matches_expr",
                        Args::new([schedule.clone(), raw_next_run_dt.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return world
                .look_up("cron.jobs:STALE_CRON_TIMEZONE_MIGRATION")
                .await;
        }
        world.look_up("cron.jobs:STALE_CRON_EXPR_EDIT").await
    })
}

/// `cron.jobs:_record_timezone_migration_catchup`
fn record_timezone_migration_catchup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let raw_next_run_dt = locals.take("raw_next_run_dt");
        let next_run_dt = locals.take("next_run_dt");
        let entry = {
            let new_1 = NewDict::default();
            new_1.put(
                text("job_id"),
                world.call(&job, "get", Args::new([text("id")])).await?,
            );
            new_1.put(text("name"), {
                let first_2 = world.call(&job, "get", Args::new([text("name")])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world.call(&job, "get", Args::new([text("id")])).await?
                }
            });
            new_1.put(
                text("expr"),
                world
                    .call(
                        &{
                            let first_3 = world
                                .call(&job, "get", Args::new([text("schedule")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("expr")]),
                    )
                    .await?,
            );
            new_1.put(
                text("stored_next_run_at"),
                world
                    .call(&raw_next_run_dt, "isoformat", Args::default())
                    .await?,
            );
            new_1.put(
                text("normalized_next_run_at"),
                world
                    .call(&next_run_dt, "isoformat", Args::default())
                    .await?,
            );
            new_1.put(
                text("fired_at"),
                world
                    .call(
                        &call(world, "cron.jobs:_hermes_now", Args::default()).await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        put_global(
            world,
            "cron.jobs",
            "_timezone_migration_catchups",
            change(
                world,
                Op::Add,
                &world
                    .look_up("cron.jobs:_timezone_migration_catchups")
                    .await?,
                &Val::Int(1),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "cron.jobs:_append_telemetry_record",
            Args::new([
                text("timezone_migration_catchups.jsonl"),
                entry.clone(),
                world
                    .look_up("cron.jobs:_timezone_migration_catchups_recent")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_write_marker`
fn write_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let text_ = locals.take("text");
        let tmp_prefix = locals.take("tmp_prefix");
        let mut done_1 = block(async {
            call(world, "cron.jobs:ensure_dirs", Args::default()).await?;
            call(
                world,
                "cron.jobs:atomic_write_text",
                Args::new([
                    op(
                        world,
                        Op::Div,
                        &world
                            .get(
                                &call(world, "cron.jobs:_current_cron_store", Args::default())
                                    .await?,
                                "cron_dir",
                            )
                            .await?,
                        &name,
                    )
                    .await?,
                    text_.clone(),
                ])
                .with("tmp_prefix", tmp_prefix.clone())
                .with("mode", Val::Int(384)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_read_marker_fields`
fn read_marker_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "cron.jobs:_current_cron_store",
                                                Args::default(),
                                            )
                                            .await?,
                                            "cron_dir",
                                        )
                                        .await?,
                                    &name,
                                )
                                .await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "split",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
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

/// `cron.jobs:_epoch_file_age`
fn epoch_file_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &call(
                                world,
                                "builtins:float",
                                Args::new([item(
                                    world,
                                    &call(
                                        world,
                                        "cron.jobs:_read_marker_fields",
                                        Args::new([name.clone()]),
                                    )
                                    .await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.jobs:_parse_jobs_file`
fn parse_jobs_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs_file = locals.take("jobs_file");
        let mut raw = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([jobs_file.clone(), text("r")]).with("encoding", text("utf-8-sig")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let f = entered_3;
            raw = world.call(&f, "read", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let mut done_4 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(world, "json:loads", Args::new([raw.clone()])).await?,
                Val::Bool(false),
            ])));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("json:JSONDecodeError").await?,
            )
            .await?
            {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        call(
                            world,
                            "json:loads",
                            Args::new([raw.clone()]).with("strict", Val::Bool(false)),
                        )
                        .await?,
                        Val::Bool(true),
                    ])));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_peek_jobs_unlocked`
fn peek_jobs_unlocked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs_file = world
            .get(
                &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                "jobs_file",
            )
            .await?;
        if !(world
            .is_true(&world.call(&jobs_file, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut data = Val::None;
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
            let _unused = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            let jobs = world
                .call(&data, "get", Args::new([text("jobs"), list(vec![])]))
                .await?;
            return Ok(
                if world
                    .is_instance(&jobs, &world.name("builtins:list")?)
                    .await?
                {
                    jobs.clone()
                } else {
                    Val::None
                },
            );
        }
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:list")?)
                .await?
            {
                data.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `cron.jobs:_jobs_file_stamp`
fn jobs_file_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs_file = locals.take("jobs_file");
        let mut done_1 = block(async {
            let st = world.call(&jobs_file, "stat", Args::default()).await?;
            return Ok(Flow::Return(Val::tuple([
                world.get(&st, "st_mtime_ns").await?,
                world.get(&st, "st_size").await?,
                world.get(&st, "st_ino").await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.jobs:_record_load_stamp`
fn record_load_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        if world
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
            .await?
        {
            let new_1 = stamp.clone();
            world
                .set(
                    &world.look_up("cron.jobs:_jobs_lock_state").await?,
                    "load_stamp",
                    new_1,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_unmerged_disk_jobs`
fn unmerged_disk_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let removed_ids = locals.take("removed_ids");
        let stamp = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("cron.jobs:_jobs_lock_state").await?,
                text("load_stamp"),
                Val::None,
            ]),
        )
        .await?;
        if !stamp.is_none()
            && (equal(
                world,
                &call(
                    world,
                    "cron.jobs:_jobs_file_stamp",
                    Args::new([world
                        .get(
                            &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                            "jobs_file",
                        )
                        .await?]),
                )
                .await?,
                &stamp,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let disk_jobs = call(world, "cron.jobs:_peek_jobs_unlocked", Args::default()).await?;
        if disk_jobs.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Cron database corrupted; refusing to overwrite ");
                        shown_1 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "cron.jobs:_current_cron_store", Args::default())
                                        .await?,
                                    "jobs_file",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut seen = set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &jobs).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let j = thing_4;
                if !(world.is_instance(&j, &world.name("builtins:dict")?).await?
                    && world
                        .is_true(&world.call(&j, "get", Args::new([text("id")])).await?)
                        .await?)
                {
                    continue;
                }
                all_2.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &j, &text("id")).await?]),
                    )
                    .await?,
                );
            }
            all_2
        })
        .await?;
        seen = change(
            world,
            Op::Or,
            &seen,
            &set(world, {
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &{
                    let first_8 = removed_ids.clone();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let i = thing_7;
                    if !world.is_true(&i).await? {
                        continue;
                    }
                    all_5.push(call(world, "builtins:str", Args::new([i.clone()])).await?);
                }
                all_5
            })
            .await?,
        )
        .await?;
        let recovered = list(vec![]);
        let mut each_9 = Each::of(world, &disk_jobs).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let disk_job = thing_10;
            if !(world
                .is_instance(&disk_job, &world.name("builtins:dict")?)
                .await?)
                || !(world
                    .is_true(
                        &world
                            .call(&disk_job, "get", Args::new([text("id")]))
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            let disk_id = call(
                world,
                "builtins:str",
                Args::new([item(world, &disk_job, &text("id")).await?]),
            )
            .await?;
            if !contains(world, &seen, &disk_id).await? {
                world
                    .call(&recovered, "append", Args::new([disk_job.clone()]))
                    .await?;
                world
                    .call(&seen, "add", Args::new([disk_id.clone()]))
                    .await?;
            }
        }
        Ok(recovered.clone())
    })
}

/// `cron.jobs:_merge_unexpected_disk_jobs`
fn merge_unexpected_disk_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let removed_ids = locals.take("removed_ids");
        let recovered = call(
            world,
            "cron.jobs:_unmerged_disk_jobs",
            Args::new([jobs.clone(), removed_ids.clone()]),
        )
        .await?;
        if !world.is_true(&recovered).await? {
            return Ok(jobs.clone());
        }
        world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Preserved %d cron job(s) present on disk but missing from the in-memory save payload (concurrent create under degraded lock or stale writer) (#80624): %s"), call(world, "builtins:len", Args::new([recovered.clone()])).await?, list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &recovered).await?;
while let Some(thing_3) = each_2.next(world).await? {
let j = thing_3;
all_1.push(world.call(&j, "get", Args::new([text("id")])).await?);
}
all_1 })])).await?;
        op(world, Op::Add, &jobs, &recovered).await
    })
}

/// `cron.jobs:_unlink_quiet`
fn unlink_quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !path.is_none() {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                call(world, "os:unlink", Args::new([path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_stage_jobs_payload`
fn stage_jobs_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs_file = locals.take("jobs_file");
        let jobs = locals.take("jobs");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "cron.jobs:mkstemp_beside",
                Args::new([jobs_file.clone()])
                    .with("suffix", text(".tmp"))
                    .with("prefix", text(".jobs_")),
            )
            .await?,
        )
        .await?;
        let fd = part_1;
        let tmp_path = part_2;
        let mut done_3 = block(async {
            let scope_4 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let f = entered_6;
                call(
                    world,
                    "json:dump",
                    Args::new([
                        {
                            let new_7 = NewDict::default();
                            new_7.put(text("jobs"), jobs.clone());
                            new_7.put(
                                text("updated_at"),
                                world
                                    .call(
                                        &call(world, "cron.jobs:_hermes_now", Args::default())
                                            .await?,
                                        "isoformat",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                            new_7.done()
                        },
                        f.clone(),
                    ])
                    .with("indent", Val::Int(2))
                    .with("ensure_ascii", Val::Bool(false)),
                )
                .await?;
                world.call(&f, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&f, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_3 = block(async {
                    call(
                        world,
                        "cron.jobs:_unlink_quiet",
                        Args::new([tmp_path.clone()]),
                    )
                    .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        done_3?;
        Ok(tmp_path.clone())
    })
}

/// `cron.jobs:_save_jobs_unlocked`
fn save_jobs_unlocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut jobs = locals.take("jobs");
        let removed_ids = locals.take("removed_ids");
        let replace = locals.take("replace");
        let jobs_file = world
            .get(
                &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                "jobs_file",
            )
            .await?;
        call(world, "cron.jobs:ensure_dirs", Args::default()).await?;
        let mut stat_before = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([jobs_file.clone(), world.get(&jobs_file, "parent").await?]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let probe = thing_2;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                stat_before = call(world, "os:stat", Args::new([probe.clone()])).await?;
                return Ok(Flow::Break);
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Break => break,
                Flow::Next | Flow::Return(_) | Flow::Continue => {}
            }
        }
        let mut tmp_path = Val::None;
        let mut done_5 = block(async {
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.look_up("cron.jobs:_SAVE_JOBS_MERGE_ATTEMPTS").await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let attempt = thing_7;
                if !world.is_true(&replace).await? {
                    jobs = call(
                        world,
                        "cron.jobs:_merge_unexpected_disk_jobs",
                        Args::new([jobs.clone()]).with("removed_ids", removed_ids.clone()),
                    )
                    .await?;
                }
                tmp_path = call(
                    world,
                    "cron.jobs:_stage_jobs_payload",
                    Args::new([jobs_file.clone(), jobs.clone()]),
                )
                .await?;
                if !world.is_true(&replace).await?
                    && (ordered(
                        world,
                        &attempt,
                        &world.look_up("cron.jobs:_SAVE_JOBS_MERGE_ATTEMPTS").await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.jobs:_unmerged_disk_jobs",
                                Args::new([jobs.clone(), removed_ids.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    call(
                        world,
                        "cron.jobs:_unlink_quiet",
                        Args::new([tmp_path.clone()]),
                    )
                    .await?;
                    tmp_path = Val::None;
                    continue;
                }
                let replaced = call(
                    world,
                    "cron.jobs:Path",
                    Args::new([call(
                        world,
                        "cron.jobs:atomic_replace",
                        Args::new([tmp_path.clone(), jobs_file.clone()]),
                    )
                    .await?]),
                )
                .await?;
                tmp_path = Val::None;
                call(
                    world,
                    "cron.jobs:fsync_directory",
                    Args::new([world.get(&replaced, "parent").await?]),
                )
                .await?;
                call(
                    world,
                    "cron.jobs:_secure_file",
                    Args::new([jobs_file.clone()]),
                )
                .await?;
                call(
                    world,
                    "cron.jobs:_preserve_file_ownership",
                    Args::new([jobs_file.clone(), stat_before.clone()]),
                )
                .await?;
                call(
                    world,
                    "cron.jobs:_record_load_stamp",
                    Args::new([Val::None]),
                )
                .await?;
                world
                    .call(
                        &world.look_up("cron.jobs:store_health").await?,
                        "note_writable",
                        Args::new([world.get(&jobs_file, "parent").await?]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_5 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_5 = block(async {
                    call(
                        world,
                        "cron.jobs:_unlink_quiet",
                        Args::new([tmp_path.clone()]),
                    )
                    .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_5? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_with_job`
fn with_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let fn_ = locals.take("fn");
        let missing = locals.take("missing");
        let scope_1 = call(world, "cron.jobs:_jobs_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let jobs = call(world, "cron.jobs:load_jobs", Args::default()).await?;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([jobs.clone()])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let job = part_6;
                if equal(
                    world,
                    &world.call(&job, "get", Args::new([text("id")])).await?,
                    &job_id,
                )
                .await?
                {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &fn_,
                                "__call__",
                                Args::new([jobs.clone(), i.clone(), job.clone()]),
                            )
                            .await?,
                    ));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(missing.clone())
    })
}

/// `cron.jobs:_complete_job_record`
fn complete_job_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        world
            .call(
                &job,
                "update",
                Args::default()
                    .with("enabled", Val::Bool(false))
                    .with("state", text("completed"))
                    .with("next_run_at", Val::None),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_activate_job_record`
fn activate_job_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        world
            .call(
                &job,
                "update",
                Args::default()
                    .with("enabled", Val::Bool(true))
                    .with("state", text("scheduled"))
                    .with("paused_at", Val::None)
                    .with("paused_reason", Val::None),
            )
            .await?;
        world
            .call(
                &job,
                "pop",
                Args::new([
                    world.look_up("cron.jobs:SKIP_MISSED_ON_RESUME").await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_normalize_workdir`
fn normalize_workdir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let workdir = locals.take("workdir");
        if workdir.is_none() {
            return Ok(Val::None);
        }
        let raw = world
            .call(
                &call(world, "builtins:str", Args::new([workdir.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::None);
        }
        let expanded = world
            .call(
                &call(world, "cron.jobs:Path", Args::new([raw.clone()])).await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&expanded, "is_absolute", Args::default())
                    .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Cron workdir must be an absolute path (got ");
shown_1 += &shown(world, &raw, 'r', "").await?;
shown_1.push_str("). Cron jobs run detached from any shell cwd, so relative paths are ambiguous.");
Val::from(shown_1) }])).await?).await);
        }
        let resolved = world.call(&expanded, "resolve", Args::default()).await?;
        if !(world
            .is_true(&world.call(&resolved, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Cron workdir does not exist: ");
                        shown_2 += &shown(world, &resolved, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.call(&resolved, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("Cron workdir is not a directory: ");
                        shown_3 += &shown(world, &resolved, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:str", Args::new([resolved.clone()])).await
    })
}

/// `cron.jobs:_normalize_enabled_toolsets`
fn normalize_enabled_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "enabled_toolsets must be a list of toolset names (or [] for none).",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &value).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let j = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([j.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([j.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `cron.jobs:_normalize_reasoning_effort`
fn normalize_reasoning_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        let text_ = world
            .call(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([value.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        let parse_reasoning_effort = world
            .look_up("hermes_constants:parse_reasoning_effort")
            .await?;
        if world
            .call(
                &parse_reasoning_effort,
                "__call__",
                Args::new([text_.clone()]),
            )
            .await?
            .is_none()
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Invalid reasoning_effort ");
shown_1 += &shown(world, &value, 'r', "").await?;
shown_1.push_str(". Valid levels: none, minimal, low, medium, high, xhigh, max, ultra (empty string clears the override).");
Val::from(shown_1) }])).await?).await);
        }
        if contains(
            world,
            &set(world, vec![text("false"), text("disabled")]).await?,
            &text_,
        )
        .await?
        {
            return Ok(text("none"));
        }
        Ok(text_.clone())
    })
}

/// `cron.jobs:<lambda>:1749`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(
            if contains(
                world,
                &set(world, vec![Val::None, text(""), Val::Bool(false)]).await?,
                &v,
            )
            .await?
            {
                Val::None
            } else {
                call(
                    world,
                    "cron.jobs:_normalize_workdir",
                    Args::new([v.clone()]),
                )
                .await?
            },
        )
    })
}

/// `cron.jobs:_oneshot_past_grace_error`
fn oneshot_past_grace_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_at = locals.take("run_at");
        call(
            world,
            "builtins:ValueError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Requested one-shot time ");
                shown_1 += &shown(world, &run_at, ' ', "").await?;
                shown_1.push_str(" is more than ");
                shown_1 += &shown(
                    world,
                    &world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("s in the past and cannot be scheduled.");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `cron.jobs:_next_run_or_reject_past_oneshot`
fn next_run_or_reject_past_oneshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parsed_schedule = locals.take("parsed_schedule");
        let label = locals.take("label");
        let fallback_run_at = locals.take("fallback_run_at");
        let what = locals.take("what");
        let timezone = locals.take("timezone");
        let next_run_at = call(
            world,
            "cron.jobs:compute_next_run",
            Args::new([parsed_schedule.clone()]).with("timezone", timezone.clone()),
        )
        .await?;
        if (equal(
            world,
            &world
                .call(&parsed_schedule, "get", Args::new([text("kind")]))
                .await?,
            &text("once"),
        )
        .await?)
            && next_run_at.is_none()
        {
            let run_at = {
                let first_1 = world
                    .call(&parsed_schedule, "get", Args::new([text("run_at")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    fallback_run_at.clone()
                }
            };
            world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Rejecting one-shot cron job %s'%s': run_at %s is outside the %ss grace window"), what.clone(), label.clone(), run_at.clone(), world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?])).await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "cron.jobs:_oneshot_past_grace_error",
                    Args::new([run_at.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(next_run_at.clone())
    })
}

/// `cron.jobs:AmbiguousJobReference.__init__`
fn ambiguous_job_reference_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let matches = locals.take("matches");
        world.set(&this, "ref", ref_.clone()).await?;
        world.set(&this, "matches", matches.clone()).await?;
        let ids = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &matches).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let m = thing_3;
                        all_1.push(item(world, &m, &text("id")).await?);
                    }
                    all_1
                })]),
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("cron.jobs:AmbiguousJobReference"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Job name '");
                    shown_4 += &shown(world, &ref_, ' ', "").await?;
                    shown_4.push_str("' is ambiguous — matches ");
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" jobs: ");
                    shown_4 += &shown(world, &ids, ' ', "").await?;
                    shown_4.push_str(". Use the job ID instead.");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_reject_terminal_activation`
fn reject_terminal_activation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let updated = locals.take("updated");
        let job_id = locals.take("job_id");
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
            && ((!contains(
                world,
                &set(world, vec![text("completed"), text("error")]).await?,
                &world
                    .call(&updated, "get", Args::new([text("state")]))
                    .await?,
            )
            .await?)
                || matches!(
                    world
                        .call(&updated, "get", Args::new([text("enabled")]))
                        .await?,
                    Val::Bool(true)
                )
                || (!world
                    .call(&updated, "get", Args::new([text("next_run_at")]))
                    .await?
                    .is_none()))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Cannot activate terminal cron job '");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(&job, "get", Args::new([text("name"), job_id.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1
                            .push_str("' through update_job; use cron resume --run-now or --at.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_apply_pin_update`
fn apply_pin_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let updates = locals.take("updates");
        if !contains(world, &updates, &text("pinned")).await? {
            return Ok(Val::None);
        }
        let pinned = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&updates, "pop", Args::new([text("pinned")]))
                .await?]),
        )
        .await?;
        if contains(world, &updates, &text("model")).await? {
            return Ok(Val::None);
        }
        if world.is_true(&pinned).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_normalize_job_optional_text",
                        Args::new([world.call(&job, "get", Args::new([text("model")])).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                let [part_1, part_2] = unpack(
                    world,
                    &call(world, "cron.jobs:_main_model_pin", Args::default()).await?,
                )
                .await?;
                put_item(world, &updates, &text("provider"), part_1).await?;
                put_item(world, &updates, &text("model"), part_2).await?;
            }
        } else {
            let [part_3, part_4] = unpack(world, &Val::tuple([Val::None, Val::None])).await?;
            put_item(world, &updates, &text("provider"), part_3).await?;
            put_item(world, &updates, &text("model"), part_4).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_normalize_job_updates`
fn normalize_job_updates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let updates = locals.take("updates");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("cron.jobs:_UPDATE_FIELD_NORMALIZERS").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let norm = part_4;
            if contains(world, &updates, &key).await? {
                put_item(
                    world,
                    &updates,
                    &key,
                    world
                        .call(
                            &norm,
                            "__call__",
                            Args::new([item(world, &updates, &key).await?]),
                        )
                        .await?,
                )
                .await?;
            }
        }
        if contains(world, &updates, &text("repeat")).await? {
            let mut rp = item(world, &updates, &text("repeat")).await?;
            let completed = world
                .call(
                    &{
                        let first_5 = world.call(&job, "get", Args::new([text("repeat")])).await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("completed"), Val::Int(0)]),
                )
                .await?;
            if world
                .is_instance(&rp, &world.name("builtins:dict")?)
                .await?
            {
                rp = call(world, "builtins:dict", Args::new([rp.clone()])).await?;
                put_item(
                    world,
                    &rp,
                    &text("times"),
                    call(
                        world,
                        "cron.jobs:normalize_repeat_value",
                        Args::new([world.call(&rp, "get", Args::new([text("times")])).await?]),
                    )
                    .await?,
                )
                .await?;
                world
                    .call(
                        &rp,
                        "setdefault",
                        Args::new([text("completed"), completed.clone()]),
                    )
                    .await?;
                put_item(world, &updates, &text("repeat"), rp.clone()).await?;
            } else {
                put_item(world, &updates, &text("repeat"), {
                    let new_6 = NewDict::default();
                    new_6.put(
                        text("times"),
                        call(
                            world,
                            "cron.jobs:normalize_repeat_value",
                            Args::new([rp.clone()]),
                        )
                        .await?,
                    );
                    new_6.put(text("completed"), completed.clone());
                    new_6.done()
                })
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_rederive_repeat_for_schedule_change`
fn rederive_repeat_for_schedule_change(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let updates = locals.take("updates");
        if (!contains(world, &updates, &text("schedule")).await?)
            || (contains(world, &updates, &text("repeat")).await?)
        {
            return Ok(Val::None);
        }
        let mut new_schedule = item(world, &updates, &text("schedule")).await?;
        if world
            .is_instance(&new_schedule, &world.name("builtins:str")?)
            .await?
        {
            new_schedule = call(
                world,
                "cron.jobs:parse_schedule",
                Args::new([new_schedule.clone()]).with(
                    "timezone",
                    world
                        .call(
                            &updates,
                            "get",
                            Args::new([
                                text("timezone"),
                                world
                                    .call(&job, "get", Args::new([text("timezone")]))
                                    .await?,
                            ]),
                        )
                        .await?,
                ),
            )
            .await?;
            put_item(world, &updates, &text("schedule"), new_schedule.clone()).await?;
        }
        let old_kind = world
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
        let new_kind = world
            .call(&new_schedule, "get", Args::new([text("kind")]))
            .await?;
        if equal(world, &old_kind, &new_kind).await? {
            return Ok(Val::None);
        }
        let repeat = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_2 = world.call(&job, "get", Args::new([text("repeat")])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        let times = world
            .call(&repeat, "get", Args::new([text("times")]))
            .await?;
        if (equal(world, &new_kind, &text("once")).await?) && times.is_none() {
            put_item(world, &repeat, &text("times"), Val::Int(1)).await?;
        } else if (!equal(world, &new_kind, &text("once")).await?)
            && (equal(world, &old_kind, &text("once")).await?)
            && (equal(world, &times, &Val::Int(1)).await?)
        {
            put_item(world, &repeat, &text("times"), Val::None).await?;
        } else {
            return Ok(Val::None);
        }
        world
            .call(
                &repeat,
                "setdefault",
                Args::new([text("completed"), Val::Int(0)]),
            )
            .await?;
        put_item(world, &updates, &text("repeat"), repeat.clone()).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_apply_schedule_update`
fn apply_schedule_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let updated = locals.take("updated");
        let updates = locals.take("updates");
        let job_id = locals.take("job_id");
        let mut updated_schedule = item(world, &updated, &text("schedule")).await?;
        if world
            .is_instance(&updated_schedule, &world.name("builtins:str")?)
            .await?
        {
            updated_schedule = call(
                world,
                "cron.jobs:parse_schedule",
                Args::new([updated_schedule.clone()]).with("timezone", updated.clone()),
            )
            .await?;
            put_item(world, &updated, &text("schedule"), updated_schedule.clone()).await?;
        }
        put_item(
            world,
            &updated,
            &text("schedule_display"),
            world
                .call(
                    &updates,
                    "get",
                    Args::new([
                        text("schedule_display"),
                        world
                            .call(
                                &updated_schedule,
                                "get",
                                Args::new([
                                    text("display"),
                                    world
                                        .call(
                                            &updated,
                                            "get",
                                            Args::new([text("schedule_display")]),
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?,
        )
        .await?;
        if !equal(
            world,
            &world
                .call(&updated, "get", Args::new([text("state")]))
                .await?,
            &text("paused"),
        )
        .await?
        {
            put_item(
                world,
                &updated,
                &text("next_run_at"),
                call(
                    world,
                    "cron.jobs:_next_run_or_reject_past_oneshot",
                    Args::new([
                        updated_schedule.clone(),
                        world
                            .call(&updated, "get", Args::new([text("name"), job_id.clone()]))
                            .await?,
                        updated_schedule.clone(),
                        text("update "),
                        world
                            .call(&updated, "get", Args::new([text("timezone")]))
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_fill_missing_next_run`
fn fill_missing_next_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let updated = locals.take("updated");
        if !(world
            .is_true(
                &world
                    .call(
                        &updated,
                        "get",
                        Args::new([text("enabled"), Val::Bool(true)]),
                    )
                    .await?,
            )
            .await?)
            || (equal(
                world,
                &world
                    .call(&updated, "get", Args::new([text("state")]))
                    .await?,
                &text("paused"),
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(&updated, "get", Args::new([text("next_run_at")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let next_run = call(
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
        if next_run.is_none()
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &updated, &text("schedule")).await?,
                        "get",
                        Args::new([text("kind")]),
                    )
                    .await?,
                &text("once"),
            )
            .await?)
        {
            let run_at = world
                .call(
                    &item(world, &updated, &text("schedule")).await?,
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
                        shown_1.push_str("Requested one-shot time ");
                        shown_1 += &shown(world, &run_at, ' ', "").await?;
                        shown_1.push_str(" is in the past (grace window: ");
                        shown_1 += &shown(
                            world,
                            &world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("s) and cannot be scheduled.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        put_item(world, &updated, &text("next_run_at"), next_run.clone()).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_claim_is_live`
fn claim_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claim = locals.take("claim");
        let now = locals.take("now");
        let ttl_seconds = locals.take("ttl_seconds");
        if !(world
            .is_instance(&claim, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(&world.call(&claim, "get", Args::new([text("at")])).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let claimed_at = call(
            world,
            "cron.jobs:_parse_aware",
            Args::new([item(world, &claim, &text("at")).await?]),
        )
        .await?;
        if claimed_at.is_none()
            || !('compare: {
                let side_3 = Val::Int(0);
                let side_1 = call(
                    world,
                    "cron.jobs:_elapsed_seconds",
                    Args::new([now.clone(), claimed_at.clone()]),
                )
                .await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = ttl_seconds.clone();
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_claim_owner_is_dead",
                        Args::new([claim.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `cron.jobs:_record_run_outcome`
fn record_run_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let success = locals.take("success");
        let error = locals.take("error");
        let delivery_error = locals.take("delivery_error");
        let status = locals.take("status");
        let now = locals.take("now");
        let silent = locals.take("silent");
        put_item(world, &job, &text("last_run_at"), now.clone()).await?;
        put_item(
            world,
            &job,
            &text("last_run_silent"),
            call(world, "builtins:bool", Args::new([silent.clone()])).await?,
        )
        .await?;
        world
            .call(&job, "pop", Args::new([text("manual_run_at"), Val::None]))
            .await?;
        world
            .call(
                &job,
                "pop",
                Args::new([text("manual_run_restore_at"), Val::None]),
            )
            .await?;
        world
            .call(
                &job,
                "pop",
                Args::new([text("manual_run_prompt"), Val::None]),
            )
            .await?;
        let delivery_failed = {
            let first_1 = Val::Bool(
                world
                    .is_instance(&delivery_error, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&delivery_error, "strip", Args::default())
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        };
        put_item(world, &job, &text("last_status"), {
            let first_2 = status.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                if !world.is_true(&success).await? {
                    text("error")
                } else {
                    if world.is_true(&delivery_failed).await? {
                        text("delivery_failed")
                    } else {
                        text("ok")
                    }
                }
            }
        })
        .await?;
        let cancelled = Val::Bool(equal(world, &status, &text("cancelled")).await?);
        put_item(
            world,
            &job,
            &text("last_error"),
            if world.is_true(&success).await? || world.is_true(&cancelled).await? {
                Val::None
            } else {
                world
                    .call(
                        &world.look_up("cron.jobs:jobs_error_text").await?,
                        "sanitize_persisted_error",
                        Args::new([error.clone()]),
                    )
                    .await?
            },
        )
        .await?;
        if world.is_true(&success).await? {
            world
                .call(
                    &job,
                    "pop",
                    Args::new([text("preflight_alerted"), Val::None]),
                )
                .await?;
            world
                .call(&job, "pop", Args::new([text("last_fire_error"), Val::None]))
                .await?;
            put_item(world, &job, &text("failure_streak"), Val::Int(0)).await?;
        } else if !world.is_true(&cancelled).await? {
            put_item(
                world,
                &job,
                &text("failure_streak"),
                op(
                    world,
                    Op::Add,
                    &call(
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
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            put_item(world, &job, &text("last_failure"), {
                let new_4 = NewDict::default();
                new_4.put(text("at"), now.clone());
                new_4.put(text("detail"), {
                    let first_6 = world
                        .call(
                            &world.look_up("cron.jobs:jobs_error_text").await?,
                            "sanitize_persisted_error",
                            Args::new([error.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let first_5 = status.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("run failed")
                            }
                        }
                    }
                });
                new_4.done()
            })
            .await?;
        }
        if world.is_true(&delivery_failed).await?
            || !(world.is_true(&silent).await?
                || (equal(world, &status, &text("delivery_queued")).await?))
        {
            put_item(
                world,
                &job,
                &text("last_delivery_error"),
                world
                    .call(
                        &world.look_up("cron.jobs:jobs_error_text").await?,
                        "sanitize_persisted_error",
                        Args::new([delivery_error.clone()]),
                    )
                    .await?,
            )
            .await?;
        }
        put_item(world, &job, &text("fire_claim"), Val::None).await?;
        world
            .call(&job, "pop", Args::new([text("pending_slot"), Val::None]))
            .await?;
        if !world
            .call(&job, "get", Args::new([text("run_claim")]))
            .await?
            .is_none()
        {
            put_item(world, &job, &text("run_claim"), Val::None).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_advance_after_run`
fn advance_after_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        let ladder_rung = locals.take("ladder_rung");
        let kind = world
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
            .await?;
        let repeat = world.call(&job, "get", Args::new([text("repeat")])).await?;
        if world.is_true(&repeat).await? {
            let times = world
                .call(&repeat, "get", Args::new([text("times")]))
                .await?;
            let finite = Val::Bool(
                !times.is_none()
                    && (ordered(world, &times, &Val::Int(0), std::cmp::Ordering::is_gt).await?),
            );
            let mut completed = world
                .call(&repeat, "get", Args::new([text("completed"), Val::Int(0)]))
                .await?;
            if !world.is_true(&ladder_rung).await?
                && !((equal(world, &kind, &text("once")).await?)
                    && world.is_true(&finite).await?
                    && (ordered(world, &completed, &Val::Int(0), std::cmp::Ordering::is_gt)
                        .await?))
            {
                completed = change(world, Op::Add, &completed, &Val::Int(1)).await?;
                put_item(world, &repeat, &text("completed"), completed.clone()).await?;
            }
            if world.is_true(&finite).await?
                && (ordered(world, &completed, &times, std::cmp::Ordering::is_ge).await?)
            {
                call(
                    world,
                    "cron.jobs:_complete_job_record",
                    Args::new([job.clone()]),
                )
                .await?;
                return Ok(Val::None);
            }
        }
        put_item(
            world,
            &job,
            &text("next_run_at"),
            call(
                world,
                "cron.jobs:compute_next_run",
                Args::new([item(world, &job, &text("schedule")).await?, now.clone()]).with(
                    "timezone",
                    world
                        .call(&job, "get", Args::new([text("timezone")]))
                        .await?,
                ),
            )
            .await?,
        )
        .await?;
        if !item(world, &job, &text("next_run_at")).await?.is_none() {
            if !equal(
                world,
                &world.call(&job, "get", Args::new([text("state")])).await?,
                &text("paused"),
            )
            .await?
            {
                put_item(world, &job, &text("state"), text("scheduled")).await?;
            }
        } else if contains(
            world,
            &set(world, vec![text("cron"), text("interval")]).await?,
            &kind,
        )
        .await?
        {
            put_item(world, &job, &text("state"), text("error")).await?;
            if !(world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("last_error")]))
                        .await?,
                )
                .await?)
            {
                put_item(world, &job, &text("last_error"), text("Failed to compute next run for recurring schedule (is the 'croniter' package installed in the gateway's Python env?)")).await?;
            }
            world.call(&world.look_up("cron.jobs:logger").await?, "error", Args::new([text("Job '%s' (%s) could not compute next_run_at; leaving enabled and marking state=error so the job is not silently disabled."), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?, kind.clone()])).await?;
        } else {
            call(
                world,
                "cron.jobs:_complete_job_record",
                Args::new([job.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_cron_config_number`
fn cron_config_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let default = locals.take("default");
        let cast = locals.take("cast");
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
            return Ok(Flow::Return(
                world
                    .call(
                        &cast,
                        "__call__",
                        Args::new([world
                            .call(&cron_cfg, "get", Args::new([key.clone(), default.clone()]))
                            .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&cast, "__call__", Args::new([default.clone()]))
                            .await?,
                    ));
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

/// `cron.jobs:_completed_oneshot_retention_days`
fn completed_oneshot_retention_days(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "cron.jobs:_cron_config_number",
            Args::new([
                text("completed_retention_days"),
                world
                    .look_up("cron.jobs:COMPLETED_ONESHOT_RETENTION_DAYS")
                    .await?,
                world.name("builtins:float")?,
            ]),
        )
        .await
    })
}

/// `cron.jobs:_sweep_completed_oneshots`
fn sweep_completed_oneshots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_jobs = locals.take("raw_jobs");
        let now = locals.take("now");
        let removed_ids = locals.take("removed_ids");
        let retention_days = call(
            world,
            "cron.jobs:_completed_oneshot_retention_days",
            Args::default(),
        )
        .await?;
        if ordered(
            world,
            &retention_days,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let cutoff = op(
            world,
            Op::Sub,
            &now,
            &call(
                world,
                "cron.jobs:timedelta",
                Args::default().with("days", retention_days.clone()),
            )
            .await?,
        )
        .await?;
        let mut removed = Val::Bool(false);
        let mut schedule = Val::None;
        let mut last_run = Val::None;
        let mut last_run_dt = Val::None;
        let mut rid = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([raw_jobs.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let rj = thing_2;
            let mut done_3 = block(async {
if !equal(world, &world.call(&rj, "get", Args::new([text("state")])).await?, &text("completed")).await? {
return Ok(Flow::Continue);
}
schedule = world.call(&rj, "get", Args::new([text("schedule")])).await?;
if !equal(world, &if world.is_instance(&schedule, &world.name("builtins:dict")?).await? { world.call(&schedule, "get", Args::new([text("kind")])).await? } else { Val::None }, &text("once")).await? {
return Ok(Flow::Continue);
}
last_run = world.call(&rj, "get", Args::new([text("last_run_at")])).await?;
last_run_dt = if world.is_instance(&last_run, &world.name("builtins:str")?).await? { call(world, "cron.jobs:_parse_aware", Args::new([last_run.clone()])).await? } else { Val::None };
if last_run_dt.is_none() || (ordered(world, &last_run_dt, &cutoff, std::cmp::Ordering::is_ge).await?) {
return Ok(Flow::Continue);
}
world.call(&raw_jobs, "remove", Args::new([rj.clone()])).await?;
removed = Val::Bool(true);
rid = world.call(&rj, "get", Args::new([text("id")])).await?;
if !removed_ids.is_none() && world.is_true(&rid).await? {
world.call(&removed_ids, "add", Args::new([call(world, "builtins:str", Args::new([rid.clone()])).await?])).await?;
}
world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s': pruning completed one-shot record (finished %s, retention %.1f days)"), world.call(&rj, "get", Args::new([text("name"), world.call(&rj, "get", Args::new([text("id"), text("?")])).await?])).await?, last_run.clone(), retention_days.clone()])).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:logger").await?,
                                "debug",
                                Args::new([
                                    text("Retention sweep skipped malformed job record %r"),
                                    world
                                        .call(&rj, "get", Args::new([text("id"), text("?")]))
                                        .await?,
                                ])
                                .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        Ok(removed.clone())
    })
}

/// `cron.jobs:_DueScan.find`
fn due_scan_find(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "raw_jobs").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let rj = thing_4;
                if !(equal(world, &item(world, &rj, &text("id")).await?, &job_id).await?) {
                    continue;
                }
                found_1 = Some(rj.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `cron.jobs:_DueScan.persist`
fn due_scan_persist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        let fields = locals.take("fields");
        let rj = world
            .call(&this, "find", Args::new([job_id.clone()]))
            .await?;
        if !rj.is_none() {
            world
                .call(&rj, "update", Args::new([fields.clone()]))
                .await?;
            world.set(&this, "needs_save", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_DueScan.retire`
fn due_scan_retire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        let rj = world
            .call(&this, "find", Args::new([job_id.clone()]))
            .await?;
        if !rj.is_none() {
            world
                .call(
                    &world.get(&this, "raw_jobs").await?,
                    "remove",
                    Args::new([rj.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "removed").await?,
                    "add",
                    Args::new([call(world, "builtins:str", Args::new([job_id.clone()])).await?]),
                )
                .await?;
            world.set(&this, "needs_save", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs:_normalize_due_scan_records`
fn normalize_due_scan_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_jobs = locals.take("raw_jobs");
        let mut changed = Val::Bool(false);
        let mut key = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(world, &raw_jobs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let rj = thing_2;
            if !(world
                .is_true(&world.call(&rj, "get", Args::new([text("id")])).await?)
                .await?)
            {
                put_item(world, &rj, &text("id"), {
                    let first_3 = world
                        .call(&rj, "pop", Args::new([text("job_id"), Val::None]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        item(
                            world,
                            &world
                                .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                                .await?,
                            &slice(world, Val::None, Val::Int(12), Val::None).await?,
                        )
                        .await?
                    }
                })
                .await?;
                changed = Val::Bool(true);
            }
            if !(world
                .is_instance(
                    &world
                        .call(&rj, "get", Args::new([text("schedule")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
            {
                put_item(world, &rj, &text("schedule"), NewDict::default().done()).await?;
                changed = Val::Bool(true);
            }
            let mut each_4 = Each::of(
                world,
                &Val::tuple([text("next_run_at"), text("last_run_at")]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                key = thing_5;
                value = world.call(&rj, "get", Args::new([key.clone()])).await?;
                if !value.is_none()
                    && (call(world, "cron.jobs:_parse_aware", Args::new([value.clone()]))
                        .await?
                        .is_none())
                {
                    world
                        .call(&rj, "pop", Args::new([key.clone(), Val::None]))
                        .await?;
                    changed = Val::Bool(true);
                }
            }
        }
        Ok(changed.clone())
    })
}

/// `cron.jobs:_self_disable_half_paused`
fn self_disable_half_paused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scan = locals.take("scan");
        let jid = world.call(&job, "get", Args::new([text("id")])).await?;
        world.call(&world.look_up("cron.jobs:logger").await?, "error", Args::new([text("Job '%s' (%s) has pause markers while enabled=true; self-disabling so it cannot fire (pause must be authoritative)."), world.call(&job, "get", Args::new([text("name"), jid.clone()])).await?, jid.clone()])).await?;
        let rj = world.call(&scan, "find", Args::new([jid.clone()])).await?;
        if rj.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &rj,
                "update",
                Args::default()
                    .with("enabled", Val::Bool(false))
                    .with("state", text("paused")),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&rj, "get", Args::new([text("paused_at")]))
                    .await?,
            )
            .await?)
        {
            put_item(
                world,
                &rj,
                &text("paused_at"),
                world
                    .call(
                        &world.get(&scan, "now").await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        }
        if !(world
            .is_true(
                &world
                    .call(&rj, "get", Args::new([text("paused_reason")]))
                    .await?,
            )
            .await?)
        {
            put_item(
                world,
                &rj,
                &text("paused_reason"),
                text("auto-disabled: enabled+paused contradiction"),
            )
            .await?;
        }
        world.set(&scan, "needs_save", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `cron.jobs:_recover_missing_next_run`
fn recover_missing_next_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scan = locals.take("scan");
        let schedule = world
            .call(
                &job,
                "get",
                Args::new([text("schedule"), NewDict::default().done()]),
            )
            .await?;
        let kind = world
            .call(&schedule, "get", Args::new([text("kind")]))
            .await?;
        let zone = world
            .call(
                &world.look_up("cron.jobs:jobs_time").await?,
                "zone_for_job",
                Args::new([job.clone()]),
            )
            .await?;
        let mut recovered_next = call(
            world,
            "cron.jobs:_recoverable_oneshot_run_at",
            Args::new([schedule.clone(), world.get(&scan, "now").await?])
                .with(
                    "last_run_at",
                    world
                        .call(&job, "get", Args::new([text("last_run_at")]))
                        .await?,
                )
                .with("zone", zone.clone()),
        )
        .await?;
        let mut recovery_kind = if world.is_true(&recovered_next).await? {
            text("one-shot")
        } else {
            Val::None
        };
        if !world.is_true(&recovered_next).await?
            && (contains(
                world,
                &set(world, vec![text("cron"), text("interval")]).await?,
                &kind,
            )
            .await?)
        {
            recovered_next = call(
                world,
                "cron.jobs:compute_next_run",
                Args::new([
                    schedule.clone(),
                    world
                        .call(
                            &world.get(&scan, "now").await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                ])
                .with(
                    "timezone",
                    world
                        .call(&job, "get", Args::new([text("timezone")]))
                        .await?,
                ),
            )
            .await?;
            if world.is_true(&recovered_next).await? {
                recovery_kind = kind.clone();
            }
        }
        if !world.is_true(&recovered_next).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &world.look_up("cron.jobs:logger").await?,
                "info",
                Args::new([
                    text("Job '%s' had no next_run_at; recovering %s run at %s"),
                    world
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
                        .await?,
                    recovery_kind.clone(),
                    recovered_next.clone(),
                ]),
            )
            .await?;
        let fields = {
            let new_1 = NewDict::default();
            new_1.put(text("next_run_at"), recovered_next.clone());
            new_1.done()
        };
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_is_recoverable_error_job",
                    Args::new([job.clone()]),
                )
                .await?,
            )
            .await?
        {
            put_item(world, &fields, &text("state"), text("scheduled")).await?;
        }
        world
            .call(&job, "update", Args::new([fields.clone()]))
            .await?;
        world
            .call(
                &scan,
                "persist",
                Args::new([item(world, &job, &text("id")).await?])
                    .all_named(&fields, world)
                    .await?,
            )
            .await?;
        Ok(recovered_next.clone())
    })
}

/// `cron.jobs:_DueJob.schedule`
fn due_job_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "job").await?,
                "get",
                Args::new([text("schedule"), NewDict::default().done()]),
            )
            .await
    })
}

/// `cron.jobs:_DueJob.kind`
fn due_job_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "schedule").await?,
                "get",
                Args::new([text("kind")]),
            )
            .await
    })
}

/// `cron.jobs:_DueJob.label`
fn due_job_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "job").await?,
                "get",
                Args::new([
                    text("name"),
                    world
                        .call(
                            &world.get(&this, "job").await?,
                            "get",
                            Args::new([text("id"), text("?")]),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `cron.jobs:_DueJob.recompute_next`
fn due_job_recompute_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "cron.jobs:compute_next_run",
            Args::new([
                world.get(&this, "schedule").await?,
                world
                    .call(
                        &world.get(&this, "scan.now").await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            ])
            .with(
                "timezone",
                world
                    .call(
                        &world.get(&this, "job").await?,
                        "get",
                        Args::new([text("timezone")]),
                    )
                    .await?,
            ),
        )
        .await
    })
}

/// `cron.jobs:_repair_timezone_shifted_cron`
fn repair_timezone_shifted_cron(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let now = world.get(&d, "scan.now").await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_instant_at_or_before",
                    Args::new([world.get(&d, "next_run_dt").await?, now.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_timezone_offset_mismatch",
                        Args::new([world.get(&d, "raw_next_run_dt").await?, now.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_stored_wall_clock_is_future",
                        Args::new([world.get(&d, "raw_next_run_dt").await?, now.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let new_next = world.call(&d, "recompute_next", Args::default()).await?;
        if !world.is_true(&new_next).await? {
            return Ok(Val::Bool(false));
        }
        world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s' next_run_at offset changed (%s -> %s). Recomputing cron run to preserve local wall-clock intent: %s"), world.get(&d, "label").await?, world.call(&world.get(&d, "raw_next_run_dt").await?, "utcoffset", Args::default()).await?, world.call(&now, "utcoffset", Args::default()).await?, new_next.clone()])).await?;
        world
            .call(
                &world.get(&d, "scan").await?,
                "persist",
                Args::new([item(world, &world.get(&d, "job").await?, &text("id")).await?])
                    .with("next_run_at", new_next.clone()),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.jobs:_rearm_stale_error_recurring`
fn rearm_stale_error_recurring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let now = world.get(&d, "scan.now").await?;
        if !((contains(
            world,
            &Val::tuple([text("cron"), text("interval")]),
            &world.get(&d, "kind").await?,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_instant_after",
                        Args::new([world.get(&d, "next_run_dt").await?, now.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_job_is_stale_error_recurring",
                        Args::new([
                            world.get(&d, "job").await?,
                            world.get(&d, "schedule").await?,
                            now.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return world.get(&d, "next_run_dt").await;
        }
        let mut recovered_next = Val::None;
        let mut recovered_next_dt = Val::None;
        if equal(world, &world.get(&d, "kind").await?, &text("interval")).await? {
            recovered_next = world.call(&now, "isoformat", Args::default()).await?;
            recovered_next_dt = now.clone();
        } else {
            recovered_next = world.call(&d, "recompute_next", Args::default()).await?;
            recovered_next_dt = if world.is_true(&recovered_next).await? {
                call(
                    world,
                    "cron.jobs:_parse_aware",
                    Args::new([recovered_next.clone()]),
                )
                .await?
            } else {
                Val::None
            };
        }
        if !(world.is_true(&recovered_next).await?
            && !recovered_next_dt.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_instant_before",
                        Args::new([
                            recovered_next_dt.clone(),
                            world.get(&d, "next_run_dt").await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return world.get(&d, "next_run_dt").await;
        }
        let jid = world
            .call(&world.get(&d, "job").await?, "get", Args::new([text("id")]))
            .await?;
        world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("cron.persisted_error.recovered job='%s' id=%s — recurring job wedged in stale last_status=error without re-firing for a full cadence; re-arming next_run_at to %s so it re-dispatches without force-run/resume"), world.call(&world.get(&d, "job").await?, "get", Args::new([text("name"), jid.clone()])).await?, jid.clone(), recovered_next.clone()])).await?;
        call(
            world,
            "cron.jobs:_record_persisted_error_recovery",
            Args::new([
                world.get(&d, "job").await?,
                world.get(&d, "next_run").await?,
            ]),
        )
        .await?;
        let new_1 = recovered_next.clone();
        put_item(
            world,
            &world.get(&d, "job").await?,
            &text("next_run_at"),
            new_1,
        )
        .await?;
        world
            .call(
                &world.get(&d, "scan").await?,
                "persist",
                Args::new([jid.clone()]).with("next_run_at", recovered_next.clone()),
            )
            .await?;
        Ok(recovered_next_dt.clone())
    })
}

/// `cron.jobs:_reanchor_stale_cron`
fn reanchor_stale_cron(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let stale_class = call(
            world,
            "cron.jobs:_classify_stale_cron_next_run",
            Args::new([
                world.get(&d, "schedule").await?,
                world.get(&d, "raw_next_run_dt").await?,
                world.get(&d, "next_run_dt").await?,
            ]),
        )
        .await?;
        if equal(
            world,
            &stale_class,
            &world.look_up("cron.jobs:STALE_CRON_EXPR_EDIT").await?,
        )
        .await?
        {
            let is_recovery_fire = world.look_up("cron.quota_hold:is_recovery_fire").await?;
            let is_retry_fire = world
                .look_up("cron.unreachable_retry:is_retry_fire")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &is_recovery_fire,
                            "__call__",
                            Args::new([
                                world.get(&d, "job").await?,
                                world.get(&d, "next_run").await?,
                            ]),
                        )
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &is_retry_fire,
                                "__call__",
                                Args::new([
                                    world.get(&d, "job").await?,
                                    world.get(&d, "next_run").await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world.look_up("cron.jobs:logger").await?,
                        "info",
                        Args::new([
                            text("cron.off_lattice_fire job='%s' id=%s expr=%r at=%s"),
                            world.get(&d, "label").await?,
                            world
                                .call(&world.get(&d, "job").await?, "get", Args::new([text("id")]))
                                .await?,
                            world
                                .call(
                                    &world.get(&d, "schedule").await?,
                                    "get",
                                    Args::new([text("expr")]),
                                )
                                .await?,
                            world.get(&d, "next_run").await?,
                        ]),
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
            let new_next = world.call(&d, "recompute_next", Args::default()).await?;
            world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s' next_run_at %s does not match its current cron expression %r (direct jobs.json edit?); re-anchoring to %s without firing."), world.get(&d, "label").await?, world.get(&d, "next_run").await?, world.call(&world.get(&d, "schedule").await?, "get", Args::new([text("expr")])).await?, new_next.clone()])).await?;
            if world.is_true(&new_next).await? {
                world
                    .call(
                        &world.get(&d, "scan").await?,
                        "persist",
                        Args::new([item(world, &world.get(&d, "job").await?, &text("id")).await?])
                            .with("next_run_at", new_next.clone()),
                    )
                    .await?;
            }
            return Ok(Val::Bool(true));
        }
        if equal(
            world,
            &stale_class,
            &world
                .look_up("cron.jobs:STALE_CRON_TIMEZONE_MIGRATION")
                .await?,
        )
        .await?
        {
            world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("cron.timezone_migration.catch_up job='%s' id=%s expr=%r stored=%s normalized=%s — stored next_run_at carries a pre-migration UTC offset (%s, now %s) and is a legal occurrence at its own wall clock; firing the due run instead of re-anchoring past it."), world.get(&d, "label").await?, world.call(&world.get(&d, "job").await?, "get", Args::new([text("id")])).await?, world.call(&world.get(&d, "schedule").await?, "get", Args::new([text("expr")])).await?, world.get(&d, "next_run").await?, world.call(&world.get(&d, "next_run_dt").await?, "isoformat", Args::default()).await?, world.call(&world.get(&d, "raw_next_run_dt").await?, "utcoffset", Args::default()).await?, world.call(&world.get(&d, "scan.now").await?, "utcoffset", Args::default()).await?])).await?;
            call(
                world,
                "cron.jobs:_record_timezone_migration_catchup",
                Args::new([
                    world.get(&d, "job").await?,
                    world.get(&d, "raw_next_run_dt").await?,
                    world.get(&d, "next_run_dt").await?,
                ]),
            )
            .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.jobs:_oneshot_dispatch_limit_reached`
fn oneshot_dispatch_limit_reached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scan = locals.take("scan");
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
        let completed = world
            .call(&repeat, "get", Args::new([text("completed"), Val::Int(0)]))
            .await?;
        if times.is_none()
            || (ordered(world, &times, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (ordered(world, &completed, &times, std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::Bool(false));
        }
        let name = world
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
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_job_running_in_this_process",
                    Args::new([world
                        .call(&job, "get", Args::new([text("id"), text("")]))
                        .await?]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s': dispatch limit reached (%d/%d) but its run is still in flight in this process — keeping entry"), name.clone(), completed.clone(), times.clone()])).await?;
            return Ok(Val::Bool(true));
        }
        if !world
            .call(&job, "get", Args::new([text("last_run_at")]))
            .await?
            .is_none()
        {
            world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Job '%s': one-shot dispatch limit reached (%d/%d) on a record that already completed a run (last_run_at=%s) — removing it WITHOUT firing. This record was re-armed without a budget reset (pre-#93615 store or hand edit); re-run it with 'hermes cron resume <job> --run-now' (#93524)."), name.clone(), completed.clone(), times.clone(), world.call(&job, "get", Args::new([text("last_run_at")])).await?])).await?;
        } else {
            world.call(&world.look_up("cron.jobs:logger").await?, "info", Args::new([text("Job '%s': one-shot dispatch limit reached (%d/%d) — removing stale due entry"), name.clone(), completed.clone(), times.clone()])).await?;
        }
        world
            .call(
                &scan,
                "retire",
                Args::new([item(world, &job, &text("id")).await?]),
            )
            .await?;
        let write_wedged = world
            .look_up("cron.jobs_oneshot_diagnostics:write_wedged")
            .await?;
        world
            .call(&write_wedged, "__call__", Args::new([job.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.jobs:_restore_unclaimed_slot`
fn restore_unclaimed_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scan = locals.take("scan");
        let unclaimed_pending_slot = world
            .look_up("cron.occurrences:unclaimed_pending_slot")
            .await?;
        let slot = world
            .call(
                &unclaimed_pending_slot,
                "__call__",
                Args::new([job.clone(), world.get(&scan, "now").await?]),
            )
            .await?;
        if slot.is_none() {
            return Ok(Val::None);
        }
        world.call(&world.look_up("cron.jobs:logger").await?, "warning", Args::new([text("Job '%s' (%s): occurrence %s was taken off the schedule but never claimed (scheduler stopped before dispatch); restoring it as the due instant (was %s)."), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id")])).await?])).await?, world.call(&job, "get", Args::new([text("id")])).await?, slot.clone(), world.call(&job, "get", Args::new([text("next_run_at")])).await?])).await?;
        put_item(world, &job, &text("next_run_at"), slot.clone()).await?;
        world
            .call(&job, "pop", Args::new([text("pending_slot"), Val::None]))
            .await?;
        let rj = world
            .call(
                &scan,
                "find",
                Args::new([item(world, &job, &text("id")).await?]),
            )
            .await?;
        if !rj.is_none() {
            world
                .call(&rj, "pop", Args::new([text("pending_slot"), Val::None]))
                .await?;
        }
        world
            .call(
                &scan,
                "persist",
                Args::new([item(world, &job, &text("id")).await?])
                    .with("next_run_at", slot.clone()),
            )
            .await?;
        Ok(slot.clone())
    })
}

/// `cron.jobs:_evaluate_due_job`
fn evaluate_due_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let scan = locals.take("scan");
        let run_claim_ttl = locals.take("run_claim_ttl");
        let now = world.get(&scan, "now").await?;
        if (equal(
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
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_claim_is_live",
                        Args::new([
                            world
                                .call(&job, "get", Args::new([text("run_claim")]))
                                .await?,
                            now.clone(),
                            run_claim_ttl.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let next_run = {
            let first_2 = call(
                world,
                "cron.jobs:_restore_unclaimed_slot",
                Args::new([job.clone(), scan.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(&job, "get", Args::new([text("next_run_at")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(
                            world,
                            "cron.jobs:_recover_missing_next_run",
                            Args::new([job.clone(), scan.clone()]),
                        )
                        .await?
                    }
                }
            }
        };
        if !world.is_true(&next_run).await? {
            return Ok(Val::Bool(false));
        }
        let zone = world
            .call(
                &world.look_up("cron.jobs:jobs_time").await?,
                "zone_for_job",
                Args::new([job.clone()]),
            )
            .await?;
        let raw_next_run_dt = world
            .call(
                &world.look_up("cron.jobs:datetime").await?,
                "fromisoformat",
                Args::new([next_run.clone()]),
            )
            .await?;
        let d = call(
            world,
            "cron.jobs:_DueJob",
            Args::new([
                job.clone(),
                scan.clone(),
                next_run.clone(),
                raw_next_run_dt.clone(),
                call(
                    world,
                    "cron.jobs:_ensure_aware",
                    Args::new([raw_next_run_dt.clone(), zone.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let kind = world.get(&d, "kind").await?;
        let recurring = Val::Bool(
            contains(
                world,
                &set(world, vec![text("cron"), text("interval")]).await?,
                &kind,
            )
            .await?,
        );
        let manual_run = Val::Bool(
            equal(
                world,
                &world
                    .call(&job, "get", Args::new([text("manual_run_at")]))
                    .await?,
                &next_run,
            )
            .await?,
        );
        let completed_occurrence = world
            .look_up("cron.occurrences:completed_occurrence")
            .await?;
        let scheduled_instant = world.look_up("cron.occurrences:scheduled_instant").await?;
        let spread_holds = world.look_up("cron.occurrences:spread_holds").await?;
        if !world.is_true(&manual_run).await?
            && world
                .is_true(
                    &world
                        .call(
                            &completed_occurrence,
                            "__call__",
                            Args::new([job.clone(), next_run.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            let new_next = if world.is_true(&recurring).await? {
                world.call(&d, "recompute_next", Args::default()).await?
            } else {
                Val::None
            };
            if world.is_true(&new_next).await? {
                world
                    .call(
                        &scan,
                        "persist",
                        Args::new([item(world, &job, &text("id")).await?])
                            .with("next_run_at", new_next.clone()),
                    )
                    .await?;
            }
            return Ok(Val::Bool(false));
        }
        if (equal(world, &kind, &text("cron")).await?)
            && !world.is_true(&manual_run).await?
            && zone.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_repair_timezone_shifted_cron",
                        Args::new([d.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        world
            .set(
                &d,
                "next_run_dt",
                call(
                    world,
                    "cron.jobs:_rearm_stale_error_recurring",
                    Args::new([d.clone()]),
                )
                .await?,
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_instant_after",
                    Args::new([world.get(&d, "next_run_dt").await?, now.clone()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(
                            &spread_holds,
                            "__call__",
                            Args::new([
                                job.clone(),
                                world.get(&d, "next_run_dt").await?,
                                now.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        put_item(
            world,
            &job,
            &text("_scheduled_instant"),
            if world.is_true(&manual_run).await? {
                Val::None
            } else {
                world
                    .call(
                        &scheduled_instant,
                        "__call__",
                        Args::new([world
                            .call(&job, "get", Args::new([text("next_run_at")]))
                            .await?]),
                    )
                    .await?
            },
        )
        .await?;
        if !world.is_true(&manual_run).await?
            && (equal(world, &kind, &text("cron")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs:_reanchor_stale_cron",
                        Args::new([d.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut grace = call(
            world,
            "cron.jobs:_compute_grace_seconds",
            Args::new([
                world.get(&d, "schedule").await?,
                world
                    .call(&job, "get", Args::new([text("grace_minutes")]))
                    .await?,
            ]),
        )
        .await?;
        let mut spread_s = Val::None;
        if world
            .is_true(&{
                spread_s = call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_3 = world
                            .call(&job, "get", Args::new([text("_spread_seconds")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                spread_s.clone()
            })
            .await?
        {
            grace = call(
                world,
                "builtins:max",
                Args::new([
                    grace.clone(),
                    op(world, Op::Add, &spread_s, &Val::Int(60)).await?,
                ]),
            )
            .await?;
        }
        let fast_forward_missed_recurring = world
            .look_up("cron.missed_runs:fast_forward_missed_recurring")
            .await?;
        let retire_expired_oneshot = world
            .look_up("cron.missed_runs:retire_expired_oneshot")
            .await?;
        if !world.is_true(&manual_run).await?
            && world.is_true(&recurring).await?
            && world
                .is_true(
                    &world
                        .call(
                            &fast_forward_missed_recurring,
                            "__call__",
                            Args::new([d.clone(), grace.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if equal(world, &kind, &text("once")).await? {
            if world
                .is_true(
                    &world
                        .call(&retire_expired_oneshot, "__call__", Args::new([d.clone()]))
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "cron.jobs:_oneshot_dispatch_limit_reached",
                            Args::new([job.clone(), scan.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(false));
            }
            let claim = {
                let new_4 = NewDict::default();
                new_4.put(
                    text("at"),
                    world.call(&now, "isoformat", Args::default()).await?,
                );
                new_4.put(
                    text("by"),
                    call(world, "cron.jobs:_machine_id", Args::default()).await?,
                );
                new_4.done()
            };
            if ordered(
                world,
                &call(
                    world,
                    "cron.jobs:_elapsed_seconds",
                    Args::new([now.clone(), world.get(&d, "next_run_dt").await?]),
                )
                .await?,
                &world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                put_item(world, &claim, &text("outage"), Val::Bool(true)).await?;
            }
            put_item(world, &job, &text("run_claim"), claim.clone()).await?;
            world
                .call(
                    &scan,
                    "persist",
                    Args::new([item(world, &job, &text("id")).await?])
                        .with("run_claim", claim.clone()),
                )
                .await?;
        }
        if !world.is_true(&manual_run).await? && world.is_true(&recurring).await? {
            let lateness = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(
                        world,
                        "cron.jobs:_elapsed_seconds",
                        Args::new([now.clone(), world.get(&d, "next_run_dt").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let dispatch_stamp = {
                let new_5 = NewDict::default();
                new_5.put(text("scheduled_at"), next_run.clone());
                new_5.put(
                    text("dispatched_at"),
                    world.call(&now, "isoformat", Args::default()).await?,
                );
                new_5.put(
                    text("lateness_seconds"),
                    call(
                        world,
                        "builtins:round",
                        Args::new([lateness.clone(), Val::Int(1)]),
                    )
                    .await?,
                );
                new_5.put(
                    text("kind"),
                    call(
                        world,
                        "cron.jobs:_classify_dispatch_lateness",
                        Args::new([
                            op(
                                world,
                                Op::Sub,
                                &lateness,
                                &world
                                    .call(
                                        &job,
                                        "get",
                                        Args::new([text("_spread_seconds"), Val::Int(0)]),
                                    )
                                    .await?,
                            )
                            .await?,
                            grace.clone(),
                        ]),
                    )
                    .await?,
                );
                new_5.done()
            };
            put_item(world, &job, &text("last_dispatch"), dispatch_stamp.clone()).await?;
            let pending_slot_stamp = world.look_up("cron.occurrences:pending_slot_stamp").await?;
            world
                .call(
                    &scan,
                    "persist",
                    Args::new([item(world, &job, &text("id")).await?])
                        .with("last_dispatch", dispatch_stamp.clone())
                        .with(
                            "pending_slot",
                            world
                                .call(
                                    &pending_slot_stamp,
                                    "__call__",
                                    Args::new([next_run.clone(), now.clone()]),
                                )
                                .await?,
                        ),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.jobs:_get_due_jobs_locked`
fn get_due_jobs_locked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_jobs = call(world, "cron.jobs:load_jobs", Args::default()).await?;
        let scan = call(
            world,
            "cron.jobs:_DueScan",
            Args::new([
                raw_jobs.clone(),
                call(world, "cron.jobs:_hermes_now", Args::default()).await?,
            ]),
        )
        .await?;
        world
            .set(
                &scan,
                "needs_save",
                call(
                    world,
                    "cron.jobs:_normalize_due_scan_records",
                    Args::new([raw_jobs.clone()]),
                )
                .await?,
            )
            .await?;
        let mut jobs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "copy:deepcopy", Args::new([raw_jobs.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let j = thing_3;
                all_1.push(
                    call(
                        world,
                        "cron.jobs:_apply_skill_fields",
                        Args::new([j.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let run_claim_ttl = call(
            world,
            "cron.jobs:_oneshot_run_claim_ttl_seconds",
            Args::default(),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "cron.jobs:_sweep_completed_oneshots",
                    Args::new([raw_jobs.clone(), world.get(&scan, "now").await?])
                        .with("removed_ids", world.get(&scan, "removed").await?),
                )
                .await?,
            )
            .await?
        {
            world.set(&scan, "needs_save", Val::Bool(true)).await?;
            jobs = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &jobs).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let j = thing_6;
                    if !(!world
                        .call(
                            &scan,
                            "find",
                            Args::new([world.call(&j, "get", Args::new([text("id")])).await?]),
                        )
                        .await?
                        .is_none())
                    {
                        continue;
                    }
                    all_4.push(j.clone());
                }
                all_4
            });
        }
        let due = list(vec![]);
        let mut each_7 = Each::of(world, &jobs).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let job = thing_8;
            let mut done_9 = block(async {
                if world
                    .is_true(
                        &call(world, "cron.jobs:is_terminal_job", Args::new([job.clone()])).await?,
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
                        .await?)
                {
                    return Ok(Flow::Continue);
                }
                if !(world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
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
                {
                    call(
                        world,
                        "cron.jobs:_self_disable_half_paused",
                        Args::new([job.clone(), scan.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Continue);
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.jobs:_evaluate_due_job",
                            Args::new([job.clone(), scan.clone(), run_claim_ttl.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&due, "append", Args::new([job.clone()])).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    done_9 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:logger").await?,
                                "exception",
                                Args::new([
                                    text("Skipping malformed cron job %r during due scan"),
                                    {
                                        let first_12 = world
                                            .call(&job, "get", Args::new([text("name")]))
                                            .await?;
                                        if world.is_true(&first_12).await? {
                                            first_12
                                        } else {
                                            {
                                                let first_11 = world
                                                    .call(&job, "get", Args::new([text("id")]))
                                                    .await?;
                                                if world.is_true(&first_11).await? {
                                                    first_11
                                                } else {
                                                    text("?")
                                                }
                                            }
                                        }
                                    },
                                ])
                                .with("exc_info", error_10.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        if world
            .is_true(&world.get(&scan, "needs_save").await?)
            .await?
        {
            let mut done_13 = block(async {
                call(
                    world,
                    "cron.jobs:save_jobs",
                    Args::new([raw_jobs.clone()]).with("removed_ids", {
                        let first_14 = world.get(&scan, "removed").await?;
                        if world.is_true(&first_14).await? {
                            first_14
                        } else {
                            Val::None
                        }
                    }),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_13 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_15.clone());
                    done_13 = block(async {
                        world
                            .call(
                                &world.look_up("cron.jobs:store_health").await?,
                                "note_unwritable",
                                Args::new([
                                    exc.clone(),
                                    text("due-scan repairs not persisted"),
                                    text("scan"),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(due.clone()));
                    })
                    .await;
                }
            }
            match done_13? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.look_up("cron.jobs:store_health").await?,
                "end_recovery_window",
                Args::new([world
                    .get(
                        &call(world, "cron.jobs:_current_cron_store", Args::default()).await?,
                        "cron_dir",
                    )
                    .await?]),
            )
            .await?;
        let mut each_16 = Each::of(world, &world.get(&scan, "on_saved").await?).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let emit = thing_17;
            world.call(&emit, "__call__", Args::default()).await?;
        }
        Ok(due.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs:_ensure_croniter", ensure_croniter),
    code!(
        "cron.jobs:_CronStorePaths.for_dir",
        cron_store_paths_for_dir
    ),
    code!(
        "cron.jobs:_SelfRemovalDelivery.__init__",
        self_removal_delivery_init
    ),
    code!("cron.jobs:_current_cron_store", current_cron_store),
    code!(
        "cron.jobs:_oneshot_run_claim_ttl_seconds",
        oneshot_run_claim_ttl_seconds
    ),
    code!(
        "cron.jobs:_job_running_in_this_process",
        job_running_in_this_process
    ),
    code!("cron.jobs:_jobs_lock_file", jobs_lock_file),
    code!("cron.jobs:_acquire_flock", acquire_flock),
    code!("cron.jobs:_release_flock", release_flock),
    code!("cron.jobs:_jobs_lock", jobs_lock),
    code!("cron.jobs:_fire_job_lock", fire_job_lock),
    code!("cron.jobs:_under_fire_fence", under_fire_fence),
    code!("cron.jobs:_job_output_dir", job_output_dir),
    code!("cron.jobs:_normalize_skill_list", normalize_skill_list),
    code!("cron.jobs:_apply_skill_fields", apply_skill_fields),
    code!("cron.jobs:_coerce_job_text", coerce_job_text),
    code!(
        "cron.jobs:_schedule_display_for_job",
        schedule_display_for_job
    ),
    code!("cron.jobs:_normalize_job_record", normalize_job_record),
    code!("cron.jobs:_has_pause_marker", has_pause_marker),
    code!(
        "cron.jobs:_is_recoverable_error_job",
        is_recoverable_error_job
    ),
    code!("cron.jobs:_secure_dir", secure_dir),
    code!("cron.jobs:_secure_file", secure_file),
    code!(
        "cron.jobs:_preserve_file_ownership",
        preserve_file_ownership
    ),
    code!("cron.jobs:_is_named_profile_path", is_named_profile_path),
    code!("cron.jobs:_ensure_cron_dir", ensure_cron_dir),
    code!("cron.jobs:_parse_clock_time", parse_clock_time),
    code!("cron.jobs:_natural_every_to_cron", natural_every_to_cron),
    code!("cron.jobs:_cron_schedule", cron_schedule),
    code!("cron.jobs:_interval_schedule", interval_schedule),
    code!("cron.jobs:_ensure_aware", ensure_aware),
    code!("cron.jobs:_elapsed_seconds", elapsed_seconds),
    code!("cron.jobs:_instant_after", instant_after),
    code!("cron.jobs:_instant_at_or_before", instant_at_or_before),
    code!("cron.jobs:_instant_before", instant_before),
    code!("cron.jobs:_seconds_after", seconds_after),
    code!("cron.jobs:_parse_aware", parse_aware),
    code!(
        "cron.jobs:_timezone_offset_mismatch",
        timezone_offset_mismatch
    ),
    code!(
        "cron.jobs:_stored_wall_clock_is_future",
        stored_wall_clock_is_future
    ),
    code!(
        "cron.jobs:_recoverable_oneshot_run_at",
        recoverable_oneshot_run_at
    ),
    code!("cron.jobs:_compute_grace_seconds", compute_grace_seconds),
    code!(
        "cron.jobs:_classify_dispatch_lateness",
        classify_dispatch_lateness
    ),
    code!(
        "cron.jobs:_job_is_stale_error_recurring",
        job_is_stale_error_recurring
    ),
    code!(
        "cron.jobs:_schedule_cadence_seconds",
        schedule_cadence_seconds
    ),
    code!(
        "cron.jobs:_append_telemetry_record",
        append_telemetry_record
    ),
    code!(
        "cron.jobs:_record_persisted_error_recovery",
        record_persisted_error_recovery
    ),
    code!(
        "cron.jobs:_cron_next_run_matches_expr",
        cron_next_run_matches_expr
    ),
    code!(
        "cron.jobs:_classify_stale_cron_next_run",
        classify_stale_cron_next_run
    ),
    code!(
        "cron.jobs:_record_timezone_migration_catchup",
        record_timezone_migration_catchup
    ),
    code!("cron.jobs:_write_marker", write_marker),
    code!("cron.jobs:_read_marker_fields", read_marker_fields),
    code!("cron.jobs:_epoch_file_age", epoch_file_age),
    code!("cron.jobs:_parse_jobs_file", parse_jobs_file),
    code!("cron.jobs:_peek_jobs_unlocked", peek_jobs_unlocked),
    code!("cron.jobs:_jobs_file_stamp", jobs_file_stamp),
    code!("cron.jobs:_record_load_stamp", record_load_stamp),
    code!("cron.jobs:_unmerged_disk_jobs", unmerged_disk_jobs),
    code!(
        "cron.jobs:_merge_unexpected_disk_jobs",
        merge_unexpected_disk_jobs
    ),
    code!("cron.jobs:_unlink_quiet", unlink_quiet),
    code!("cron.jobs:_stage_jobs_payload", stage_jobs_payload),
    code!("cron.jobs:_save_jobs_unlocked", save_jobs_unlocked),
    code!("cron.jobs:_with_job", with_job),
    code!("cron.jobs:_complete_job_record", complete_job_record),
    code!("cron.jobs:_activate_job_record", activate_job_record),
    code!("cron.jobs:_normalize_workdir", normalize_workdir),
    code!(
        "cron.jobs:_normalize_enabled_toolsets",
        normalize_enabled_toolsets
    ),
    code!(
        "cron.jobs:_normalize_reasoning_effort",
        normalize_reasoning_effort
    ),
    code!("cron.jobs:<lambda>:1749", lambda),
    code!(
        "cron.jobs:_oneshot_past_grace_error",
        oneshot_past_grace_error
    ),
    code!(
        "cron.jobs:_next_run_or_reject_past_oneshot",
        next_run_or_reject_past_oneshot
    ),
    code!(
        "cron.jobs:AmbiguousJobReference.__init__",
        ambiguous_job_reference_init
    ),
    code!(
        "cron.jobs:_reject_terminal_activation",
        reject_terminal_activation
    ),
    code!("cron.jobs:_apply_pin_update", apply_pin_update),
    code!("cron.jobs:_normalize_job_updates", normalize_job_updates),
    code!(
        "cron.jobs:_rederive_repeat_for_schedule_change",
        rederive_repeat_for_schedule_change
    ),
    code!("cron.jobs:_apply_schedule_update", apply_schedule_update),
    code!("cron.jobs:_fill_missing_next_run", fill_missing_next_run),
    code!("cron.jobs:_claim_is_live", claim_is_live),
    code!("cron.jobs:_record_run_outcome", record_run_outcome),
    code!("cron.jobs:_advance_after_run", advance_after_run),
    code!("cron.jobs:_cron_config_number", cron_config_number),
    code!(
        "cron.jobs:_completed_oneshot_retention_days",
        completed_oneshot_retention_days
    ),
    code!(
        "cron.jobs:_sweep_completed_oneshots",
        sweep_completed_oneshots
    ),
    code!("cron.jobs:_DueScan.find", due_scan_find),
    code!("cron.jobs:_DueScan.persist", due_scan_persist),
    code!("cron.jobs:_DueScan.retire", due_scan_retire),
    code!(
        "cron.jobs:_normalize_due_scan_records",
        normalize_due_scan_records
    ),
    code!(
        "cron.jobs:_self_disable_half_paused",
        self_disable_half_paused
    ),
    code!(
        "cron.jobs:_recover_missing_next_run",
        recover_missing_next_run
    ),
    code!("cron.jobs:_DueJob.schedule", due_job_schedule),
    code!("cron.jobs:_DueJob.kind", due_job_kind),
    code!("cron.jobs:_DueJob.label", due_job_label),
    code!("cron.jobs:_DueJob.recompute_next", due_job_recompute_next),
    code!(
        "cron.jobs:_repair_timezone_shifted_cron",
        repair_timezone_shifted_cron
    ),
    code!(
        "cron.jobs:_rearm_stale_error_recurring",
        rearm_stale_error_recurring
    ),
    code!("cron.jobs:_reanchor_stale_cron", reanchor_stale_cron),
    code!(
        "cron.jobs:_oneshot_dispatch_limit_reached",
        oneshot_dispatch_limit_reached
    ),
    code!("cron.jobs:_restore_unclaimed_slot", restore_unclaimed_slot),
    code!("cron.jobs:_evaluate_due_job", evaluate_due_job),
    code!("cron.jobs:_get_due_jobs_locked", get_due_jobs_locked),
];
