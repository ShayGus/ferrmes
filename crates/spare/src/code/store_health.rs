//! `cron.store_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.store_health:describe_error`
fn describe_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let code_ = call(
            world,
            "errno:errorcode.get",
            Args::new([
                {
                    let first_1 = world.get(&exc, "errno").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Int(0)
                    }
                },
                text(""),
            ]),
        )
        .await?;
        let text_ = {
            let first_2 = world.get(&exc, "strerror").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(world, "builtins:str", Args::new([exc.clone()])).await?
            }
        };
        Ok(if world.is_true(&code_).await? {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &code_, ' ', "").await?;
                shown_3.push_str(": ");
                shown_3 += &shown(world, &text_, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            text_.clone()
        })
    })
}

/// `cron.store_health:note_writable`
fn note_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        if !(world
            .is_true(&world.look_up("cron.store_health:_degraded").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut record = Val::None;
        let scope_1 = world.look_up("cron.store_health:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            record = world
                .call(
                    &world.look_up("cron.store_health:_degraded").await?,
                    "pop",
                    Args::new([
                        call(
                            world,
                            "cron.store_health:_key",
                            Args::new([cron_dir.clone()]),
                        )
                        .await?,
                        Val::None,
                    ]),
                )
                .await?;
            if !record.is_none() {
                world
                    .set(
                        &record,
                        "recovered_at",
                        call(world, "time:time", Args::default()).await?,
                    )
                    .await?;
                let new_3 = record.clone();
                put_item(
                    world,
                    &world.look_up("cron.store_health:_recovered").await?,
                    &world.get(&record, "store").await?,
                    new_3,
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
        if record.is_none() {
            return Ok(Val::None);
        }
        world.call(&world.look_up("cron.store_health:logger").await?, "warning", Args::new([text("Cron store %s is writable again; %d skipped run(s), catching up once per job"), world.get(&record, "store").await?, world.get(&record, "skipped_runs").await?])).await?;
        call(
            world,
            "cron.store_health:_notify",
            Args::new([text("recovered"), record.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.store_health:outage_covers`
fn outage_covers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        let due_at = locals.take("due_at");
        let grace = locals.take("grace");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world.look_up("cron.store_health:_degraded").await?,
                            "get",
                            Args::new([call(
                                world,
                                "cron.store_health:_key",
                                Args::new([cron_dir.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    world
                        .call(
                            &world.look_up("cron.store_health:_recovered").await?,
                            "get",
                            Args::new([call(
                                world,
                                "cron.store_health:_key",
                                Args::new([cron_dir.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if (!r.is_none()
                    && (ordered(
                        world,
                        &world.get(&r, "since").await?,
                        &op(world, Op::Add, &due_at, &grace).await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?)
                    && ((world.get(&r, "recovered_at").await?.is_none())
                        || (ordered(
                            world,
                            &due_at,
                            &world.get(&r, "recovered_at").await?,
                            std::cmp::Ordering::is_le,
                        )
                        .await?)))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.store_health:end_recovery_window`
fn end_recovery_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        if world
            .is_true(&world.look_up("cron.store_health:_recovered").await?)
            .await?
        {
            let scope_1 = world.look_up("cron.store_health:_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world
                    .call(
                        &world.look_up("cron.store_health:_recovered").await?,
                        "pop",
                        Args::new([
                            call(
                                world,
                                "cron.store_health:_key",
                                Args::new([cron_dir.clone()]),
                            )
                            .await?,
                            Val::None,
                        ]),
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

/// `cron.store_health:recheck_idle`
fn recheck_idle(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&world.look_up("cron.store_health:_degraded").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let cron_dir = call(world, "cron.store_health:_active_cron_dir", Args::default()).await?;
        let record = world
            .call(
                &world.look_up("cron.store_health:_degraded").await?,
                "get",
                Args::new([call(
                    world,
                    "cron.store_health:_key",
                    Args::new([cron_dir.clone()]),
                )
                .await?]),
            )
            .await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        if record.is_none()
            || ((!world.get(&record, "last_probe").await?.is_none())
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &now,
                        &world.get(&record, "last_probe").await?,
                    )
                    .await?,
                    &world
                        .look_up("cron.store_health:PROBE_INTERVAL_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?))
        {
            return Ok(Val::None);
        }
        world.set(&record, "last_probe", now.clone()).await?;
        let mut error = call(
            world,
            "cron.store_health:probe_store",
            Args::new([cron_dir.clone()]),
        )
        .await?;
        if error.is_none() {
            let jobs_lock = world.look_up("cron.jobs:_jobs_lock").await?;
            let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
            let save_jobs = world.look_up("cron.jobs:save_jobs").await?;
            let mut done_1 = block(async {
                let scope_2 = world.call(&jobs_lock, "__call__", Args::default()).await?;
                enter(world, &scope_2).await?;
                let done_3 = block(async {
                    world
                        .call(
                            &save_jobs,
                            "__call__",
                            Args::new([world
                                .call(&load_jobs, "__call__", Args::default())
                                .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_2, done_3).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_4.clone());
                    done_1 = block(async {
                        error = exc.clone();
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
        let scope_5 = world.look_up("cron.store_health:_lock").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            world
                .set(
                    &record,
                    "error",
                    call(
                        world,
                        "cron.store_health:describe_error",
                        Args::new([error.clone()]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.store_health:probe_report`
fn probe_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        let error = call(
            world,
            "cron.store_health:probe_store",
            Args::new([cron_dir.clone()]),
        )
        .await?;
        if error.is_none() {
            return Ok(Val::None);
        }
        let mut since = Val::None;
        let mut done_1 = block(async {
            since = world
                .get(
                    &world
                        .call(
                            &op(world, Op::Div, &cron_dir, &text("jobs.json")).await?,
                            "stat",
                            Args::default(),
                        )
                        .await?,
                    "st_mtime",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    since = Val::None;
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
            "cron.store_health:_report_fields",
            Args::new([
                call(world, "builtins:str", Args::new([cron_dir.clone()])).await?,
                call(
                    world,
                    "cron.store_health:describe_error",
                    Args::new([error.clone()]),
                )
                .await?,
                since.clone(),
            ]),
        )
        .await
    })
}

/// `cron.store_health:probe_store`
fn probe_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        if !(world
            .is_true(&world.call(&cron_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mkstemp_beside = world.look_up("utils:mkstemp_beside").await?;
        let jobs_file = op(world, Op::Div, &cron_dir, &text("jobs.json")).await?;
        let mut size = Val::None;
        let mut done_1 = block(async {
            size = op(
                world,
                Op::Add,
                &world
                    .get(
                        &world.call(&jobs_file, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &Val::Int(4096),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    size = Val::Int(4096);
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
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                call(world, "posixpath:realpath", Args::new([jobs_file.clone()])).await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([op(world, Op::Div, &cron_dir, &text(".tick.lock")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let target = thing_4;
            if world
                .is_true(&call(world, "posixpath:exists", Args::new([target.clone()])).await?)
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "os:access",
                            Args::new([target.clone(), world.look_up("os:W_OK").await?]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return call(
                    world,
                    "builtins:OSError",
                    Args::new([
                        world.look_up("errno:EACCES").await?,
                        call(
                            world,
                            "os:strerror",
                            Args::new([world.look_up("errno:EACCES").await?]),
                        )
                        .await?,
                        target.clone(),
                    ]),
                )
                .await;
            }
        }
        let mut tmp = Val::None;
        let chunk = op(world, Op::Mul, &Val::from(vec![0]), &Val::Int(65_536)).await?;
        let mut done_5 = block(async {
            let [part_6, part_7] = unpack(
                world,
                &world
                    .call(
                        &mkstemp_beside,
                        "__call__",
                        Args::new([jobs_file.clone()]).with("prefix", text(".probe_")),
                    )
                    .await?,
            )
            .await?;
            let fd = part_6;
            tmp = part_7;
            let scope_8 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
            let entered_10 = enter(world, &scope_8).await?;
            let done_9 = block(async {
                let f = entered_10;
                let mut each_11 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            Val::Int(0),
                            size.clone(),
                            call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let offset = thing_12;
                    world
                        .call(
                            &f,
                            "write",
                            Args::new([item(
                                world,
                                &chunk,
                                &slice(
                                    world,
                                    Val::None,
                                    op(world, Op::Sub, &size, &offset).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?;
                }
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
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_5 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_13.clone());
                done_5 = block(async {
                    return Ok(Flow::Return(exc.clone()));
                })
                .await;
            }
        }
        let end_14 = block(async {
            if !tmp.is_none() {
                let scope_15 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_15).await?;
                let done_16 = block(async {
                    call(world, "os:unlink", Args::new([tmp.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_15, done_16).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_14 {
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

pub(super) static NAMES: Names = &[
    code!("cron.store_health:describe_error", describe_error),
    code!("cron.store_health:note_writable", note_writable),
    code!("cron.store_health:outage_covers", outage_covers),
    code!("cron.store_health:end_recovery_window", end_recovery_window),
    code!("cron.store_health:recheck_idle", recheck_idle),
    code!("cron.store_health:probe_report", probe_report),
    code!("cron.store_health:probe_store", probe_store),
];
