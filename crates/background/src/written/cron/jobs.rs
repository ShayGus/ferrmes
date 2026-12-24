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
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
        let end_3 = block(async {
            world.call(&lock_fd, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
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
            let end_3 = block(async {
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
            match end_3 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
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
match leave(world, &scope_11, done_12).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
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
match done_10? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let done_14 = block(async {
locals.give(Val::None).await?;
Ok(Flow::Next)
}).await;
let end_15 = block(async {
if !lock_fd.is_none() {
call(world, "cron.jobs:_release_flock", Args::new([lock_fd.clone()])).await?;
}
Ok(Flow::Next)
}).await?;
match end_15 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_14? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
let end_16 = block(async {
let new_17 = Val::Int(0);
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "depth", new_17).await?;
let new_18 = Val::None;
world.set(&world.look_up("cron.jobs:_jobs_lock_state").await?, "load_stamp", new_18).await?;
Ok(Flow::Next)
}).await?;
match end_16 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_9? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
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
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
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
            let end_5 = block(async {
                world.call(&local_lock, "release", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_5 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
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
            match done_8? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            put_item(world, &held_locks, &lock_key, acquired.clone()).await?;
            let done_10 = block(async {
                locals.give(acquired.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_11 = block(async {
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
            match end_11 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_10? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_12 = block(async {
            world.call(&local_lock, "release", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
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
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(missing.clone())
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
    code!("cron.jobs:_jobs_lock_file", jobs_lock_file),
    code!("cron.jobs:_acquire_flock", acquire_flock),
    code!("cron.jobs:_release_flock", release_flock),
    code!("cron.jobs:_jobs_lock", jobs_lock),
    code!("cron.jobs:_fire_job_lock", fire_job_lock),
    code!("cron.jobs:_under_fire_fence", under_fire_fence),
    code!("cron.jobs:_job_output_dir", job_output_dir),
    code!("cron.jobs:_secure_dir", secure_dir),
    code!("cron.jobs:_secure_file", secure_file),
    code!("cron.jobs:_is_named_profile_path", is_named_profile_path),
    code!("cron.jobs:_ensure_cron_dir", ensure_cron_dir),
    code!("cron.jobs:_ensure_aware", ensure_aware),
    code!("cron.jobs:_parse_aware", parse_aware),
    code!("cron.jobs:_compute_grace_seconds", compute_grace_seconds),
    code!(
        "cron.jobs:_schedule_cadence_seconds",
        schedule_cadence_seconds
    ),
    code!("cron.jobs:_with_job", with_job),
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
        "cron.jobs:AmbiguousJobReference.__init__",
        ambiguous_job_reference_init
    ),
];
