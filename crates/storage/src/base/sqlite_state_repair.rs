//! `persistence.sqlite._state.repair` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.repair:_sidecars`
fn sidecars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.repair:_DB_SIDECAR_SUFFIXES")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let suffix = thing_3;
                    all_1.push(
                        world
                            .call(
                                &db_path,
                                "with_name",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &world.get(&db_path, "name").await?,
                                    &suffix,
                                )
                                .await?]),
                            )
                            .await?,
                    );
                }
                all_1
            }))
            .await
    })
}

/// `persistence.sqlite._state.repair:_read_offline`
fn read_offline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let what = locals.take("what");
        let reader = locals.take("reader");
        let mut liveconnectionerror = Val::None;
        let mut offline_file_access = Val::None;
        let mut done_1 = block(async {
            liveconnectionerror = world
                .look_up("hermes_cli.sqlite_safe_read:LiveConnectionError")
                .await?;
            offline_file_access = world
                .look_up("hermes_cli.sqlite_safe_read:offline_file_access")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    let [part_3, part_4] = unpack(
                        world,
                        &Val::tuple([
                            world.closure(
                                "persistence.sqlite._state.repair:_read_offline.<locals>.<lambda>",
                                &[],
                                read_offline_lambda,
                                vec![
                                    Param {
                                        name: "_p",
                                        kind: "",
                                        default: None,
                                    },
                                    Param {
                                        name: "_k",
                                        kind: "**",
                                        default: None,
                                    },
                                ],
                                &[],
                            ),
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?;
                    offline_file_access = part_3;
                    liveconnectionerror = part_4;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut done_5 = block(async {
            let scope_6 = world
                .call(
                    &offline_file_access,
                    "__call__",
                    Args::new([db_path.clone()]).with("what", what.clone()),
                )
                .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                return Ok(Flow::Return(
                    world.call(&reader, "__call__", Args::default()).await?,
                ));
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_5 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([liveconnectionerror.clone(), world.name("builtins:OSError")?]),
            )
            .await?
            {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `persistence.sqlite._state.repair:_read_offline.<locals>.<lambda>`
fn read_offline_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "contextlib:nullcontext", Args::default()).await?)
    })
}

/// `persistence.sqlite._state.repair:_claim_repair_attempt`
fn claim_repair_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let scope_1 = world
            .look_up("persistence.sqlite._state.repair:_repair_attempt_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.repair:_repair_attempted_paths")
                    .await?,
                &call(world, "builtins:str", Args::new([db_path.clone()])).await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.repair:_repair_attempted_paths")
                        .await?,
                    "add",
                    Args::new([call(world, "builtins:str", Args::new([db_path.clone()])).await?]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_open_lock_file`
fn open_lock_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let suffix = locals.take("suffix");
        let what = locals.take("what");
        let tail = locals.take("tail");
        let lock_path = world
            .call(
                &db_path,
                "with_name",
                Args::new([
                    op(world, Op::Add, &world.get(&db_path, "name").await?, &suffix).await?,
                ]),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&lock_path, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            return Ok(Flow::Return(Val::tuple([
                lock_path.clone(),
                world
                    .call(&lock_path, "open", Args::new([text("a+b")]))
                    .await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.repair:logger")
                                .await?,
                            "warning",
                            Args::new([
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("Could not open state.db ");
                                    shown_3 += &shown(world, &what, ' ', "").await?;
                                    shown_3.push_str(" lock %s (%s) — ");
                                    shown_3 += &shown(world, &tail, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                                lock_path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([lock_path.clone(), Val::None])));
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

/// `persistence.sqlite._state.repair:_msvcrt_lock`
fn msvcrt_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let flag_name = locals.take("flag_name");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let msvcrt = world.look_up("msvcrt").await?;
        world
            .call(&handle, "seek", Args::new([Val::Int(0)]))
            .await?;
        world
            .call(
                &msvcrt,
                "locking",
                Args::new([
                    world.call(&handle, "fileno", Args::default()).await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([msvcrt.clone(), flag_name.clone()]),
                    )
                    .await?,
                    Val::Int(1),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_try_lock_nonblocking`
fn try_lock_nonblocking(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        if world
            .is_true(
                &world
                    .look_up("persistence.sqlite._state.repair:_IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "persistence.sqlite._state.repair:_msvcrt_lock",
                Args::new([handle.clone(), text("LK_NBLCK")]),
            )
            .await?;
        } else {
            let fcntl = world.look_up("fcntl").await?;
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        world.call(&handle, "fileno", Args::default()).await?,
                        op(
                            world,
                            Op::Or,
                            &world.get(&fcntl, "LOCK_EX").await?,
                            &world.get(&fcntl, "LOCK_NB").await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_release_lock_handle`
fn release_lock_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let clear_record = locals.take("clear_record");
        let scope_1 = call(world, "contextlib:closing", Args::new([handle.clone()])).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                if world
                    .is_true(
                        &world
                            .look_up("persistence.sqlite._state.repair:_IS_WINDOWS")
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "persistence.sqlite._state.repair:_msvcrt_lock",
                        Args::new([handle.clone(), text("LK_UNLCK")]),
                    )
                    .await?;
                } else {
                    let fcntl = world.look_up("fcntl").await?;
                    if world.is_true(&clear_record).await? {
                        call(
                            world,
                            "persistence.sqlite._state.repair:_clear_lock_holder_record",
                            Args::new([handle.clone()]),
                        )
                        .await?;
                    }
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([
                                world.call(&handle, "fileno", Args::default()).await?,
                                world.get(&fcntl, "LOCK_UN").await?,
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_acquire_repair_lock_windows`
fn acquire_repair_lock_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let handle = locals.take("handle");
        let timeout = locals.take("timeout");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let mut exc = Val::None;
        loop {
            let mut done_1 = block(async {
                call(
                    world,
                    "persistence.sqlite._state.repair:_try_lock_nonblocking",
                    Args::new([handle.clone()]),
                )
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
                        world.name("builtins:BlockingIOError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite._state.repair:is_advisory_lock_contention", Args::new([exc.clone()])).await?).await?) {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("Could not acquire state.db repair lock %s (%s) — skipping schema surgery on a non-contention error."), lock_path.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
if ordered(world, &call(world, "time:monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "time:sleep", Args::new([world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_POLL_SECONDS").await?])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
    })
}

/// `persistence.sqlite._state.repair:_cross_process_repair_lock`
fn cross_process_repair_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let [part_1, part_2] = unpack(world, &call(world, "persistence.sqlite._state.repair:_open_lock_file", Args::new([db_path.clone(), text(".repair.lock"), text("repair"), text("skipping schema surgery rather than running it without cross-process authority.")])).await?).await?;
        let lock_path = part_1;
        let mut handle = part_2;
        if handle.is_none() {
            locals.give(Val::Bool(false)).await?;
            return Ok(Val::None);
        }
        let mut acquired = Val::Bool(false);
        let done_3 = block(async {
if world.is_true(&world.look_up("persistence.sqlite._state.repair:_IS_WINDOWS").await?).await? {
acquired = call(world, "persistence.sqlite._state.repair:_acquire_repair_lock_windows", Args::new([lock_path.clone(), handle.clone(), world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_TIMEOUT_SECONDS").await?])).await?;
}
else {
let [part_4, part_5] = unpack(world, &call(world, "persistence.sqlite._state.repair:_acquire_db_flock", Args::new([call(world, "builtins:str", Args::new([lock_path.clone()])).await?, handle.clone(), world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_TIMEOUT_SECONDS").await?, world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_POLL_SECONDS").await?, text("state.db repair lock")])).await?).await?;
acquired = part_4;
handle = part_5;
}
if acquired.is_none() {
acquired = Val::Bool(false);
} else if !world.is_true(&acquired).await? {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("state.db repair lock %s held by another process for more than %.0fs — skipping schema surgery in this process to avoid racing the repairer. Recorded holder: %s."), lock_path.clone(), world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_TIMEOUT_SECONDS").await?, call(world, "persistence.sqlite._state.repair:_describe_lock_holder", Args::new([if world.is_true(&world.look_up("persistence.sqlite._state.repair:_IS_WINDOWS").await?).await? { Val::None } else { call(world, "persistence.sqlite._state.repair:_read_lock_holder_record", Args::new([handle.clone()])).await? }])).await?])).await?;
}
locals.give(acquired.clone()).await?;
Ok(Flow::Next)
}).await;
        block(async {
            if world.is_true(&acquired).await? {
                call(
                    world,
                    "persistence.sqlite._state.repair:_release_lock_handle",
                    Args::new([handle.clone()]).with("clear_record", Val::Bool(true)),
                )
                .await?;
            } else {
                world.call(&handle, "close", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_3?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_try_acquire_auto_maintenance_lock`
fn try_acquire_auto_maintenance_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite._state.repair:_open_lock_file",
                Args::new([
                    db_path.clone(),
                    text(".auto-maintenance.lock"),
                    text("auto-maintenance"),
                    text("skipping automatic maintenance."),
                ]),
            )
            .await?,
        )
        .await?;
        let _lock_path = part_1;
        let handle = part_2;
        let mut done_3 = block(async {
            if !handle.is_none() {
                call(
                    world,
                    "persistence.sqlite._state.repair:_try_lock_nonblocking",
                    Args::new([handle.clone()]),
                )
                .await?;
            }
            return Ok(Flow::Return(handle.clone()));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:BlockingIOError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    world.call(&handle, "close", Args::default()).await?;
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

/// `persistence.sqlite._state.repair:_bump_schema_cookie`
fn bump_schema_cookie(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            let current = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA schema_version")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA schema_version=");
                        shown_2 += &shown(
                            world,
                            &op(
                                world,
                                Op::And,
                                &op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:int", Args::new([current.clone()]))
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                &Val::Int(2_147_483_647),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.look_up("sqlite3:DatabaseError").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.repair:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Could not bump state.db schema cookie: %s"),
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

/// `persistence.sqlite._state.repair:_mask_volatile_header`
fn mask_volatile_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let head = locals.take("head");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(96),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(head.clone());
        }
        let buf = call(world, "builtins:bytearray", Args::new([head.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._state.repair:_FINGERPRINT_VOLATILE_HEADER_RANGES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let start = part_3;
            let end = part_4;
            let new_5 = op(
                world,
                Op::Mul,
                &Val::from(vec![0]),
                &op(world, Op::Sub, &end, &start).await?,
            )
            .await?;
            put_item(
                world,
                &buf,
                &slice(world, start.clone(), end.clone(), Val::None).await?,
                new_5,
            )
            .await?;
        }
        call(world, "builtins:bytes", Args::new([buf.clone()])).await
    })
}

/// `persistence.sqlite._state.repair:_repair_backup_headroom_bytes`
fn repair_backup_headroom_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let total_bytes = locals.take("total_bytes");
        call(
            world,
            "builtins:max",
            Args::new([
                world
                    .look_up("persistence.sqlite._state.repair:_REPAIR_BACKUP_MIN_FREE_BYTES")
                    .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &total_bytes,
                        &world
                            .look_up(
                                "persistence.sqlite._state.repair:_REPAIR_BACKUP_FREE_FRACTION",
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._state.repair:_disk_budget`
fn disk_budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let refusal = locals.take("refusal");
        let mut need = Val::None;
        let mut usage = Val::None;
        let mut done_1 = block(async {
            need = op(
                world,
                Op::Add,
                &world
                    .get(
                        &world.call(&db_path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite._state.repair:_sidecars",
                                Args::new([db_path.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !(world
                                .is_true(&world.call(&p, "exists", Args::default()).await?)
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(
                                world
                                    .get(&world.call(&p, "stat", Args::default()).await?, "st_size")
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
            )
            .await?;
            usage = call(
                world,
                "shutil:disk_usage",
                Args::new([world.get(&db_path, "parent").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("could not determine free space on ");
                            shown_6 +=
                                &shown(world, &world.get(&db_path, "parent").await?, ' ', "")
                                    .await?;
                            shown_6.push_str(" (");
                            shown_6 += &shown(world, &exc, ' ', "").await?;
                            shown_6.push_str("); refusing the ");
                            shown_6 += &shown(world, &refusal, ' ', "").await?;
                            shown_6.push_str(" rather than risk filling the volume");
                            Val::from(shown_6)
                        },
                        Val::Int(0),
                        Val::Int(0),
                        Val::Int(0),
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            Val::None,
            need.clone(),
            world.get(&usage, "free").await?,
            call(
                world,
                "persistence.sqlite._state.repair:_repair_backup_headroom_bytes",
                Args::new([world.get(&usage, "total").await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite._state.repair:_repair_scratch_space_error`
fn repair_scratch_space_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite._state.repair:_disk_budget",
                Args::new([db_path.clone(), text("repair snapshot")]),
            )
            .await?,
        )
        .await?;
        let error = part_1;
        let snapshot_bytes = part_2;
        let free = part_3;
        let headroom = part_4;
        if !error.is_none() {
            return Ok(error.clone());
        }
        if ordered(
            world,
            &free,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &snapshot_bytes,
                    &op(world, Op::Mul, &Val::Int(2), &snapshot_bytes).await?,
                )
                .await?,
                &headroom,
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("only ");
            shown_5 += &shown(
                world,
                &op(world, Op::Div, &free, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_5.push_str("GB free on ");
            shown_5 += &shown(world, &world.get(&db_path, "parent").await?, ' ', "").await?;
            shown_5.push_str("; the repair snapshot needs up to ");
            shown_5 += &shown(
                world,
                &op(world, Op::Div, &snapshot_bytes, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_5.push_str("GB, VACUUM may need another ");
            shown_5 += &shown(
                world,
                &op(
                    world,
                    Op::Div,
                    &op(world, Op::Mul, &Val::Int(2), &snapshot_bytes).await?,
                    &Val::Float(1000000000.0),
                )
                .await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_5.push_str("GB, and ");
            shown_5 += &shown(
                world,
                &op(world, Op::Div, &headroom, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_5.push_str("GB must remain as headroom. Free disk space, then retry.");
            Val::from(shown_5)
        })
    })
}

/// `persistence.sqlite._state.repair:_backup_free_space_error`
fn backup_free_space_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let hint = world
            .call(
                &world
                    .look_up("persistence.sqlite._state.repair:_MANUAL_RECOVER_HINT")
                    .await?,
                "format",
                Args::default().with("db_path", db_path.clone()),
            )
            .await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite._state.repair:_disk_budget",
                Args::new([db_path.clone(), text("forensic copy")]),
            )
            .await?,
        )
        .await?;
        let error = part_1;
        let need = part_2;
        let free = part_3;
        let headroom = part_4;
        if !error.is_none() {
            return Ok({
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &error, ' ', "").await?;
                shown_5.push_str(". ");
                shown_5 += &shown(world, &hint, ' ', "").await?;
                Val::from(shown_5)
            });
        }
        if ordered(
            world,
            &op(world, Op::Sub, &free, &need).await?,
            &headroom,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("only ");
            shown_6 += &shown(
                world,
                &op(world, Op::Div, &free, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_6.push_str("GB free on ");
            shown_6 += &shown(world, &world.get(&db_path, "parent").await?, ' ', "").await?;
            shown_6.push_str("; copying the damaged DB needs ");
            shown_6 += &shown(
                world,
                &op(world, Op::Div, &need, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_6.push_str("GB and must leave ");
            shown_6 += &shown(
                world,
                &op(world, Op::Div, &headroom, &Val::Float(1000000000.0)).await?,
                ' ',
                ".2f",
            )
            .await?;
            shown_6.push_str("GB headroom. ");
            shown_6 += &shown(world, &hint, ' ', "").await?;
            Val::from(shown_6)
        })
    })
}

/// `persistence.sqlite._state.repair:_repair_snapshot_timeout_seconds`
fn repair_snapshot_timeout_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let mut source_bytes = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(source_path.clone());
                all_3.extend(
                    world
                        .items(
                            &call(
                                world,
                                "persistence.sqlite._state.repair:_sidecars",
                                Args::new([source_path.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let candidate = thing_2;
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:FileNotFoundError")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                source_bytes = change(
                    world,
                    Op::Add,
                    &source_bytes,
                    &world
                        .get(
                            &world.call(&candidate, "stat", Args::default()).await?,
                            "st_size",
                        )
                        .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
        }
        call(world, "builtins:max", Args::new([world.look_up("persistence.sqlite._state.repair:_REPAIR_LOCK_TIMEOUT_SECONDS").await?, op(world, Op::Div, &source_bytes, &world.look_up("persistence.sqlite._state.repair:_REPAIR_SNAPSHOT_MIN_THROUGHPUT_BYTES_PER_SECOND").await?).await?])).await
    })
}

/// `persistence.sqlite._state.repair:_repair_failure_consumes_attempt`
fn repair_failure_consumes_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if !(world
            .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut error_code = Val::None;
        if world
            .is_instance(
                &{
                    error_code = call(
                        world,
                        "builtins:getattr",
                        Args::new([exc.clone(), text("sqlite_errorcode"), Val::None]),
                    )
                    .await?;
                    error_code.clone()
                },
                &world.name("builtins:int")?,
            )
            .await?
        {
            return Ok(Val::Bool(
                contains(
                    world,
                    &Val::tuple([
                        world.look_up("sqlite3:SQLITE_CORRUPT").await?,
                        world.look_up("sqlite3:SQLITE_NOTADB").await?,
                    ]),
                    &op(world, Op::And, &error_code, &Val::Int(255)).await?,
                )
                .await?,
            ));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    text("file is not a database"),
                    text("database disk image is malformed"),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if contains(
                    world,
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &m,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.sqlite._state.repair:_repair_ledger_path`
fn repair_ledger_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        world
            .call(
                &db_path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&db_path, "name").await?,
                    &text(".repair-attempts.json"),
                )
                .await?]),
            )
            .await
    })
}

/// `persistence.sqlite._state.repair:_db_fingerprint`
fn db_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.shared("db_path");
        let sample = world.closure(
            "persistence.sqlite._state.repair:_db_fingerprint.<locals>._sample",
            &[],
            db_fingerprint_sample,
            vec![],
            &[("db_path", &db_path)],
        );
        call(
            world,
            "persistence.sqlite._state.repair:_read_offline",
            Args::new([db_path.get(), text("fingerprint"), sample.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._state.repair:_db_fingerprint.<locals>._sample`
fn db_fingerprint_sample(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.shared("db_path");
        let st = world.call(&db_path.get(), "stat", Args::default()).await?;
        let mut head = Val::None;
        let mut tail = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([db_path.get(), text("rb")]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let fh = entered_3;
head = world.call(&fh, "read", Args::new([world.look_up("persistence.sqlite._state.repair:_FINGERPRINT_SAMPLE_BYTES").await?])).await?;
world.call(&fh, "seek", Args::new([call(world, "builtins:max", Args::new([Val::Int(0), op(world, Op::Sub, &world.get(&st, "st_size").await?, &world.look_up("persistence.sqlite._state.repair:_FINGERPRINT_SAMPLE_BYTES").await?).await?])).await?])).await?;
tail = if ordered(world, &world.get(&st, "st_size").await?, &world.look_up("persistence.sqlite._state.repair:_FINGERPRINT_SAMPLE_BYTES").await?, std::cmp::Ordering::is_gt).await? { world.call(&fh, "read", Args::new([world.look_up("persistence.sqlite._state.repair:_FINGERPRINT_SAMPLE_BYTES").await?])).await? } else { Val::from(Vec::new()) };
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &world.get(&st, "st_size").await?, ' ', "").await?;
            shown_4.push_str(":");
            shown_4 += &shown(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &call(
                                        world,
                                        "persistence.sqlite._state.repair:_mask_volatile_header",
                                        Args::new([head.clone()]),
                                    )
                                    .await?,
                                    &tail,
                                )
                                .await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(32), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite._state.repair:_backup_content_identity`
fn backup_content_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.shared("db_path");
        let digest = world.closure(
            "persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest",
            &[],
            backup_content_identity_digest,
            vec![],
            &[("db_path", &db_path)],
        );
        call(
            world,
            "persistence.sqlite._state.repair:_read_offline",
            Args::new([db_path.get(), text("backup-identity"), digest.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest`
fn backup_content_identity_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.shared("db_path");
        let hasher = call(world, "hashlib:sha256", Args::default()).await?;
        let members = list({
            let mut all_1 = Vec::new();
            all_1.push(Val::tuple([text("main"), db_path.get()]));
            all_1.extend(world.items(&world.iterator(&list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &call(world, "builtins:zip", Args::new([world.look_up("persistence.sqlite._state.repair:_DB_SIDECAR_SUFFIXES").await?, call(world, "persistence.sqlite._state.repair:_sidecars", Args::new([db_path.get()])).await?])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let sfx = part_5;
let p = part_6;
if !(world.is_true(&world.call(&p, "exists", Args::default()).await?).await?) { continue; }
all_2.push(Val::tuple([sfx.clone(), p.clone()]));
}
all_2 })).await?).await?);
            all_1
        });
        let fh = Shared::of(Val::None);
        let mut chunk = Val::None;
        let mut each_7 = Each::of(world, &members).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let label = part_9;
            let path = part_10;
            world
                .call(
                    &hasher,
                    "update",
                    Args::new([world
                        .call(
                            &{
                                let mut shown_11 = String::new();
                                shown_11.push_str("\u{0}");
                                shown_11 += &shown(world, &label, ' ', "").await?;
                                shown_11.push_str(":");
                                shown_11 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &world.call(&path, "stat", Args::default()).await?,
                                            "st_size",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_11.push_str("\u{0}");
                                Val::from(shown_11)
                            },
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            let scope_12 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("rb")]),
            )
            .await?;
            let entered_14 = enter(world, &scope_12).await?;
            let done_13 = block(async {
fh.set(entered_14);
let mut each_15 = Each::of(world, &call(world, "builtins:iter", Args::new([world.closure("persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest.<locals>.<lambda>", &[], backup_content_identity_digest_lambda, vec![], &[("fh", &fh)]), Val::from(Vec::new())])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
chunk = thing_16;
world.call(&hasher, "update", Args::new([chunk.clone()])).await?;
}
Ok(Flow::Next)
}).await;
            leave(world, &scope_12, done_13).await?;
        }
        world.call(&hasher, "hexdigest", Args::default()).await
    })
}

/// `persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest.<locals>.<lambda>`
fn backup_content_identity_digest_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fh = locals.shared("fh");
        Ok(world
            .call(
                &fh.get(),
                "read",
                Args::new([op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?]),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.repair:_read_repair_ledger`
fn read_repair_ledger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let raw = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite._state.repair:_repair_ledger_path",
                            Args::new([db_path.clone()]),
                        )
                        .await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8")),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?
                {
                    raw.clone()
                } else {
                    NewDict::default().done()
                },
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(NewDict::default().done())
    })
}

/// `persistence.sqlite._state.repair:_persistent_repair_attempts_exhausted`
fn persistent_repair_attempts_exhausted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let ledger = call(
            world,
            "persistence.sqlite._state.repair:_read_repair_ledger",
            Args::new([db_path.clone()]),
        )
        .await?;
        let recorded = world
            .call(&ledger, "get", Args::new([text("fingerprint")]))
            .await?;
        let fp = call(
            world,
            "persistence.sqlite._state.repair:_db_fingerprint",
            Args::new([db_path.clone()]),
        )
        .await?;
        let mut same = Val::None;
        let mut done_1 = block(async {
            same = if !fp.is_none() {
                Val::Bool(equal(world, &recorded, &fp).await?)
            } else {
                {
                    let first_3 = Val::Bool(
                        world
                            .is_instance(&recorded, &world.name("builtins:str")?)
                            .await?,
                    );
                    if world.is_true(&first_3).await? {
                        world
                            .call(
                                &recorded,
                                "startswith",
                                Args::new([{
                                    let mut shown_2 = String::new();
                                    shown_2 += &shown(
                                        world,
                                        &world
                                            .get(
                                                &world
                                                    .call(&db_path, "stat", Args::default())
                                                    .await?,
                                                "st_size",
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_2.push_str(":");
                                    Val::from(shown_2)
                                }]),
                            )
                            .await?
                    } else {
                        first_3
                    }
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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
        Ok({
            let first_5 = same.clone();
            if world.is_true(&first_5).await? {
                Val::Bool(
                    ordered(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([world
                                .call(
                                    &ledger,
                                    "get",
                                    Args::new([text("failed_attempts"), Val::Int(0)]),
                                )
                                .await?]),
                        )
                        .await?,
                        &world
                            .look_up(
                                "persistence.sqlite._state.repair:_MAX_PERSISTENT_REPAIR_ATTEMPTS",
                            )
                            .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                )
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite._state.repair:_persistent_repair_exhausted_error`
fn persistent_repair_exhausted_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        let profile_arg = world
            .call(&profile_cli_selector, "__call__", Args::default())
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("automatic repair has already failed ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._state.repair:_MAX_PERSISTENT_REPAIR_ATTEMPTS")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" times on this exact file — the corruption is beyond the schema/FTS repair strategies (likely b-tree page damage). Manual recovery required: restore a backup, or salvage with `hermes ");
            shown_1 += &shown(world, &profile_arg, ' ', "").await?;
            shown_1.push_str("sessions recover --source ");
            shown_1 += &shown(world, &db_path, ' ', "").await?;
            shown_1.push_str(" --inspect-only`, then (if it reports recoverable) `hermes ");
            shown_1 += &shown(world, &profile_arg, ' ', "").await?;
            shown_1.push_str("sessions recover --source ");
            shown_1 += &shown(world, &db_path, ' ', "").await?;
            shown_1.push_str(" --output recovered-state.db` (recovery snapshots the damaged file first, then runs the page-level `.recover` lane on the copy; do NOT point a raw `sqlite3` shell at the live database). Delete ");
            shown_1 += &shown(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "persistence.sqlite._state.repair:_repair_ledger_path",
                            Args::new([db_path.clone()]),
                        )
                        .await?,
                        "name",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" to force another automatic attempt.");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._state.repair:_record_repair_outcome`
fn record_repair_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let repaired = locals.take("repaired");
        let fingerprint = locals.take("fingerprint");
        let ledger_path = call(
            world,
            "persistence.sqlite._state.repair:_repair_ledger_path",
            Args::new([db_path.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            if world.is_true(&repaired).await? {
                world
                    .call(
                        &ledger_path,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let ledger = call(
                world,
                "persistence.sqlite._state.repair:_read_repair_ledger",
                Args::new([db_path.clone()]),
            )
            .await?;
            let recorded = world
                .call(&ledger, "get", Args::new([text("fingerprint")]))
                .await?;
            let mut fp = if !fingerprint.is_none() {
                fingerprint.clone()
            } else {
                call(
                    world,
                    "persistence.sqlite._state.repair:_db_fingerprint",
                    Args::new([db_path.clone()]),
                )
                .await?
            };
            if fp.is_none() {
                if !(world
                    .is_instance(&recorded, &world.name("builtins:str")?)
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                fp = recorded.clone();
            }
            let attempts = if equal(world, &recorded, &fp).await? {
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &ledger,
                                "get",
                                Args::new([text("failed_attempts"), Val::Int(0)]),
                            )
                            .await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?
            } else {
                Val::Int(1)
            };
            let stamp = world
                .call(
                    &call(world, "datetime:datetime.now", Args::default()).await?,
                    "isoformat",
                    Args::default().with("timespec", text("seconds")),
                )
                .await?;
            world
                .call(
                    &ledger_path,
                    "write_text",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([{
                            let new_2 = NewDict::default();
                            new_2.put(text("fingerprint"), fp.clone());
                            new_2.put(text("failed_attempts"), attempts.clone());
                            new_2.put(text("last_attempt"), stamp.clone());
                            new_2.done()
                        }]),
                    )
                    .await?])
                    .with("encoding", text("utf-8")),
                )
                .await?;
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
                            &world
                                .look_up("persistence.sqlite._state.repair:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Could not update state.db repair ledger: %s"),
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_existing_malformed_backups`
fn existing_malformed_backups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let prefix = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
            shown_1.push_str(".malformed-backup-");
            Val::from(shown_1)
        };
        let mut found = Val::None;
        let mut done_2 = block(async {
found = list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&world.get(&db_path, "parent").await?, "iterdir", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let p = thing_5;
if !(world.is_true(&world.call(&world.get(&p, "name").await?, "startswith", Args::new([prefix.clone()])).await?).await? && !(world.is_true(&world.call(&world.get(&p, "name").await?, "endswith", Args::new([world.look_up("persistence.sqlite._state.repair:_DB_SIDECAR_SUFFIXES").await?])).await?).await?)) { continue; }
all_3.push(p.clone());
}
all_3 });
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:sorted", Args::new([found.clone()]).with("key", world.closure("persistence.sqlite._state.repair:_existing_malformed_backups.<locals>.<lambda>", &[], existing_malformed_backups_lambda, vec![Param { name: "p", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await
    })
}

/// `persistence.sqlite._state.repair:_existing_malformed_backups.<locals>.<lambda>`
fn existing_malformed_backups_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok(world.get(&p, "name").await?)
    })
}

/// `persistence.sqlite._state.repair:_prune_malformed_backups`
fn prune_malformed_backups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let keep = locals.take("keep");
        let mut victim = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.repair:_existing_malformed_backups",
                    Args::new([db_path.clone()]),
                )
                .await?,
                &slice(world, keep.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let stale = thing_2;
            let mut each_3 = Each::of(
                world,
                &Val::tuple({
                    let mut all_5 = Vec::new();
                    all_5.push(stale.clone());
                    all_5.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "persistence.sqlite._state.repair:_sidecars",
                                    Args::new([stale.clone()]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_5
                }),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                victim = thing_4;
                let mut done_6 = block(async {
                    world
                        .call(
                            &victim,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_7.clone());
                        done_6 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.repair:logger")
                                        .await?,
                                    "warning",
                                    Args::new([
                                        text("Could not prune stale DB backup %s: %s"),
                                        victim.clone(),
                                        exc.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_6?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_publish_backup_bundle`
fn publish_backup_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let staging = locals.take("staging");
        let backup_path = locals.take("backup_path");
        let main = Val::tuple([db_path.clone(), staging.clone(), backup_path.clone()]);
        let sidecars = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        world
                            .look_up("persistence.sqlite._state.repair:_DB_SIDECAR_SUFFIXES")
                            .await?,
                        call(
                            world,
                            "persistence.sqlite._state.repair:_sidecars",
                            Args::new([db_path.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let suffix = part_4;
                let sidecar = part_5;
                if !(world
                    .is_true(&world.call(&sidecar, "exists", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    sidecar.clone(),
                    world
                        .call(
                            &staging,
                            "with_name",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&staging, "name").await?,
                                &suffix,
                            )
                            .await?]),
                        )
                        .await?,
                    world
                        .call(
                            &backup_path,
                            "with_name",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&backup_path, "name").await?,
                                &suffix,
                            )
                            .await?]),
                        )
                        .await?,
                ]));
            }
            all_1
        });
        let published = list(vec![]);
        let mut done_6 = block(async {
            let mut staged = Val::None;
            let mut each_7 = Each::of(
                world,
                &Val::tuple({
                    let mut all_12 = Vec::new();
                    all_12.push(main.clone());
                    all_12.extend(world.items(&sidecars).await?);
                    all_12
                }),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
                let src = part_9;
                staged = part_10;
                let _dst = part_11;
                call(
                    world,
                    "shutil:copy2",
                    Args::new([src.clone(), staged.clone()]),
                )
                .await?;
            }
            let mut each_13 = Each::of(
                world,
                &Val::tuple({
                    let mut all_18 = Vec::new();
                    all_18.extend(world.items(&sidecars).await?);
                    all_18.push(main.clone());
                    all_18
                }),
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16, part_17] = unpack(world, &thing_14).await?;
                let _src_2 = part_15;
                staged = part_16;
                let dst = part_17;
                call(
                    world,
                    "os:replace",
                    Args::new([staged.clone(), dst.clone()]),
                )
                .await?;
                world
                    .call(&published, "append", Args::new([dst.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_6 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    let mut each_20 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_22 = Vec::new();
                            all_22.extend(
                                world
                                    .items(
                                        &world
                                            .iterator(&list({
                                                let mut all_23 = Vec::new();
                                                let mut each_24 = Each::of(
                                                    world,
                                                    &Val::tuple({
                                                        let mut all_26 = Vec::new();
                                                        all_26
                                                            .extend(world.items(&sidecars).await?);
                                                        all_26.push(main.clone());
                                                        all_26
                                                    }),
                                                )
                                                .await?;
                                                while let Some(thing_25) =
                                                    each_24.next(world).await?
                                                {
                                                    let [part_27, part_28, part_29] =
                                                        unpack(world, &thing_25).await?;
                                                    let _s = part_27;
                                                    let staged_2 = part_28;
                                                    let _d = part_29;
                                                    all_23.push(staged_2.clone());
                                                }
                                                all_23
                                            }))
                                            .await?,
                                    )
                                    .await?,
                            );
                            all_22.extend(world.items(&published).await?);
                            all_22
                        }),
                    )
                    .await?;
                    while let Some(thing_21) = each_20.next(world).await? {
                        let victim = thing_21;
                        let scope_30 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.name("builtins:OSError")?]),
                        )
                        .await?;
                        enter(world, &scope_30).await?;
                        let done_31 = block(async {
                            world
                                .call(
                                    &victim,
                                    "unlink",
                                    Args::default().with("missing_ok", Val::Bool(true)),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        leave(world, &scope_30, done_31).await?;
                    }
                    return Err(error_19.clone());
                })
                .await;
            }
        }
        done_6?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_backup_db_file`
fn backup_db_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut reason = Val::None;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:ImportError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let has_live_connection = world.look_up("hermes_cli.sqlite_safe_read:has_live_connection").await?;
if world.is_true(&world.call(&has_live_connection, "__call__", Args::new([db_path.clone()])).await?).await? {
reason = { let mut shown_3 = String::new();
shown_3.push_str("a connection to ");
shown_3 += &shown(world, &db_path, ' ', "").await?;
shown_3.push_str(" is still open in this process; raw-copying it would cancel that connection's POSIX advisory locks. Close all SessionDB handles first.");
Val::from(shown_3) };
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "error", Args::new([text("Refusing to raw-copy %s for backup: %s"), db_path.clone(), reason.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::None, reason.clone()])));
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let stamp = world
            .call(
                &call(world, "datetime:datetime.now", Args::default()).await?,
                "strftime",
                Args::new([text("%Y%m%d_%H%M%S")]),
            )
            .await?;
        let mut backup_path = world
            .call(
                &db_path,
                "with_name",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
                    shown_4.push_str(".malformed-backup-");
                    shown_4 += &shown(world, &stamp, ' ', "").await?;
                    Val::from(shown_4)
                }]),
            )
            .await?;
        let mut each_5 = Each::of(
            world,
            &call(world, "itertools:count", Args::new([Val::Int(1)])).await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let seq = thing_6;
            if !(world
                .is_true(&world.call(&backup_path, "exists", Args::default()).await?)
                .await?)
            {
                break;
            }
            backup_path = world
                .call(
                    &db_path,
                    "with_name",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7 +=
                            &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
                        shown_7.push_str(".malformed-backup-");
                        shown_7 += &shown(world, &stamp, ' ', "").await?;
                        shown_7.push_str("_");
                        shown_7 += &shown(world, &seq, ' ', "").await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        }
        let mut done_8 = block(async {
let mut old = Val::None;
let mut each_9 = Each::of(world, &Val::tuple([{ let mut shown_11 = String::new();
shown_11 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
shown_11.push_str(".backup-staging-*");
Val::from(shown_11) }, { let mut shown_12 = String::new();
shown_12 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
shown_12.push_str(".malformed-backup-*.incomplete*");
Val::from(shown_12) }])).await?;
while let Some(thing_10) = each_9.next(world).await? {
let pattern = thing_10;
let mut each_13 = Each::of(world, &world.call(&world.get(&db_path, "parent").await?, "glob", Args::new([pattern.clone()])).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
old = thing_14;
let scope_15 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_15).await?;
let done_16 = block(async {
world.call(&old, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_15, done_16).await?;
}
}
let scope_17 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_17).await?;
let done_18 = block(async {
let mut newest = Val::None;
if world.is_true(&{ newest = item(world, &call(world, "persistence.sqlite._state.repair:_existing_malformed_backups", Args::new([db_path.clone()])).await?, &slice(world, Val::None, Val::Int(1), Val::None).await?).await?; newest.clone() }).await? {
let src_id = call(world, "persistence.sqlite._state.repair:_backup_content_identity", Args::new([db_path.clone()])).await?;
if !src_id.is_none() && (equal(world, &call(world, "persistence.sqlite._state.repair:_backup_content_identity", Args::new([item(world, &newest, &Val::Int(0)).await?])).await?, &src_id).await?) {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "info", Args::new([text("Reusing existing forensic backup %s (identical to the damaged DB)."), item(world, &newest, &Val::Int(0)).await?])).await?;
return Ok(Flow::Return(Val::tuple([item(world, &newest, &Val::Int(0)).await?, Val::None])));
}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_17, done_18).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
if !{ reason = call(world, "persistence.sqlite._state.repair:_backup_free_space_error", Args::new([db_path.clone()])).await?; reason.clone() }.is_none() {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "error", Args::new([text("Refusing forensic backup of %s: %s"), db_path.clone(), reason.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::None, reason.clone()])));
}
call(world, "persistence.sqlite._state.repair:_publish_backup_bundle", Args::new([db_path.clone(), world.call(&db_path, "with_name", Args::new([{ let mut shown_19 = String::new();
shown_19 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
shown_19.push_str(".backup-staging-");
shown_19 += &shown(world, &stamp, ' ', "").await?;
Val::from(shown_19) }])).await?, backup_path.clone()])).await?;
call(world, "persistence.sqlite._state.repair:_prune_malformed_backups", Args::new([db_path.clone()])).await?;
return Ok(Flow::Return(Val::tuple([backup_path.clone(), Val::None])));
}).await;
        if let Err(error_20) = &done_8 {
            let error_20 = error_20.clone();
            if takes(world, &error_20, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_20.clone());
                done_8 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.repair:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Could not back up malformed DB %s: %s"),
                                db_path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([Val::None, {
                        let mut shown_21 = String::new();
                        shown_21.push_str("backup copy failed: ");
                        shown_21 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_21)
                    }])));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_rw_or_vanished`
fn rw_or_vanished(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let mode = op(
            world,
            Op::Or,
            &world.look_up("os:R_OK").await?,
            &world.look_up("os:W_OK").await?,
        )
        .await?;
        Ok({
            let first_2 = call(world, "os:access", Args::new([p.clone(), mode.clone()])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        !(world
                            .is_true(&world.call(&p, "exists", Args::default()).await?)
                            .await?),
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(world, "os:access", Args::new([p.clone(), mode.clone()])).await?
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite._state.repair:preflight_db_writability`
fn preflight_db_writability(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let db_label = locals.take("db_label");
        let directory_only = locals.take("directory_only");
        if (equal(
            world,
            &call(world, "builtins:str", Args::new([db_path.clone()])).await?,
            &text(":memory:"),
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([db_path.clone()])).await?,
                            "startswith",
                            Args::new([text("file:")]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut home = Val::None;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            home = world
                .call(
                    &call(
                        world,
                        "persistence.sqlite._state.repair:Path",
                        Args::new([call(
                            world,
                            "persistence.sqlite._state.repair:get_hermes_home",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let sidecars = Val::tuple([
            world
                .call(
                    &db_path,
                    "with_name",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&db_path, "name").await?,
                        &text("-wal"),
                    )
                    .await?]),
                )
                .await?,
            world
                .call(
                    &db_path,
                    "with_name",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&db_path, "name").await?,
                        &text("-shm"),
                    )
                    .await?]),
                )
                .await?,
        ]);
        let files = if world.is_true(&directory_only).await? {
            Val::tuple([])
        } else {
            call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_6 = Vec::new();
                            all_6.push(db_path.clone());
                            all_6.extend(world.items(&sidecars).await?);
                            all_6
                        }),
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let p_2 = thing_5;
                        if !(world
                            .is_true(&world.call(&p_2, "is_file", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_3.push(Val::tuple([p_2.clone(), Val::Bool(false)]));
                    }
                    all_3
                })]),
            )
            .await?
        };
        let mut each_7 = Each::of(
            world,
            &list({
                let mut all_11 = Vec::new();
                all_11.push(Val::tuple([
                    world.get(&db_path, "parent").await?,
                    Val::Bool(true),
                ]));
                all_11.extend(world.items(&files).await?);
                all_11
            }),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let p = part_9;
            let is_dir = part_10;
            if (world.is_true(&is_dir).await?
                && !(world
                    .is_true(&world.call(&p, "is_dir", Args::default()).await?)
                    .await?))
                || world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._state.repair:_rw_or_vanished",
                            Args::new([p.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            let x = if world.is_true(&is_dir).await? {
                text("x")
            } else {
                text("")
            };
            let mut in_scope = Val::Bool(false);
            let scope_12 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?;
            enter(world, &scope_12).await?;
            let done_13 = block(async {
                in_scope = {
                    let first_14 = Val::Bool(!home.is_none());
                    if world.is_true(&first_14).await? {
                        world
                            .call(
                                &world.call(&p, "resolve", Args::default()).await?,
                                "is_relative_to",
                                Args::new([home.clone()]),
                            )
                            .await?
                    } else {
                        first_14
                    }
                };
                if world.is_true(&in_scope).await? {
                    call(
                        world,
                        "os:chmod",
                        Args::new([
                            p.clone(),
                            op(
                                world,
                                Op::Or,
                                &op(
                                    world,
                                    Op::Or,
                                    &op(
                                        world,
                                        Op::Or,
                                        &world
                                            .get(
                                                &world.call(&p, "stat", Args::default()).await?,
                                                "st_mode",
                                            )
                                            .await?,
                                        &world.look_up("stat:S_IRUSR").await?,
                                    )
                                    .await?,
                                    &world.look_up("stat:S_IWUSR").await?,
                                )
                                .await?,
                                &if world.is_true(&is_dir).await? {
                                    world.look_up("stat:S_IXUSR").await?
                                } else {
                                    Val::Int(0)
                                },
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_12, done_13).await?;
            if world.is_true(&in_scope).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "os:access",
                            Args::new([
                                p.clone(),
                                op(
                                    world,
                                    Op::Or,
                                    &world.look_up("os:R_OK").await?,
                                    &world.look_up("os:W_OK").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.repair:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("%s preflight: repaired read-only %s (chmod u+rw%s)"),
                            db_label.clone(),
                            p.clone(),
                            x.clone(),
                        ]),
                    )
                    .await?;
                continue;
            }
            let wal_note = if world
                .is_true(
                    &world
                        .call(
                            &world.get(&p, "name").await?,
                            "endswith",
                            Args::new([text("-wal")]),
                        )
                        .await?,
                )
                .await?
            {
                text(
                    " Do NOT delete the -wal file — it contains committed data that will be merged into the database once it is writable.",
                )
            } else {
                text("")
            };
            return Err(raised(world, &call(world, "sqlite3:OperationalError", Args::new([{ let mut shown_15 = String::new();
shown_15 += &shown(world, &db_label, ' ', "").await?;
shown_15.push_str(" is not writable: ");
shown_15 += &shown(world, &if world.is_true(&is_dir).await? { text("directory") } else { text("file") }, ' ', "").await?;
shown_15.push_str(" ");
shown_15 += &shown(world, &p, ' ', "").await?;
shown_15.push_str(" is read-only for this user. Hermes needs read-write access to open the database. Fix with: chmod u+rw");
shown_15 += &shown(world, &x, ' ', "").await?;
shown_15.push_str(" '");
shown_15 += &shown(world, &p, ' ', "").await?;
shown_15.push_str("' (files owned by another user may need sudo/chown).");
shown_15 += &shown(world, &wal_note, ' ', "").await?;
Val::from(shown_15) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_connect_repair_durable`
fn connect_repair_durable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let timeout = locals.take("timeout");
        let connect_tracked = world
            .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
            .await?;
        let conn = world
            .call(
                &connect_tracked,
                "__call__",
                Args::new([db_path.clone()])
                    .with("tracking_path", db_path.clone())
                    .with("timeout", timeout.clone())
                    .with("isolation_level", Val::None),
            )
            .await?;
        call(
            world,
            "persistence.sqlite._state.repair:_reapply_durability_barriers",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._state.repair:_repair_conn`
fn repair_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let timeout = locals.take("timeout");
        call(
            world,
            "contextlib:closing",
            Args::new([call(
                world,
                "persistence.sqlite._state.repair:_connect_repair_durable",
                Args::new([db_path.clone()]).with("timeout", timeout.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.repair:_reapply_durability_barriers`
fn reapply_durability_barriers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let apply_macos_checkpoint_barrier = world
            .look_up("sqlite_support:_apply_macos_checkpoint_barrier")
            .await?;
        let enforce_macos_synchronous_full = world
            .look_up("sqlite_support:_enforce_macos_synchronous_full")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &apply_macos_checkpoint_barrier,
                    "__call__",
                    Args::new([conn.clone()]),
                )
                .await?;
            world
                .call(
                    &enforce_macos_synchronous_full,
                    "__call__",
                    Args::new([conn.clone()]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `persistence.sqlite._state.repair:_close_unpinned`
fn close_unpinned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([text("PRAGMA locking_mode=NORMAL")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world.call(&conn, "close", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_open_exclusive`
fn open_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let begin = locals.take("begin");
        let conn = call(
            world,
            "persistence.sqlite._state.repair:_connect_repair_durable",
            Args::new([db_path.clone()]).with("timeout", Val::Float(0.0)),
        )
        .await?;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    text("PRAGMA locking_mode=EXCLUSIVE"),
                    begin.clone(),
                    text("ROLLBACK"),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let statement = thing_3;
                world
                    .call(&conn, "execute", Args::new([statement.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "persistence.sqlite._state.repair:_close_unpinned",
                        Args::new([conn.clone()]),
                    )
                    .await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._state.repair:_exclusive_repair_db_guard`
fn exclusive_repair_db_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut guard = Val::None;
        let mut done_1 = block(async {
            guard = call(
                world,
                "persistence.sqlite._state.repair:_open_exclusive",
                Args::new([db_path.clone(), text("BEGIN EXCLUSIVE")]),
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
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    locals.give(Val::tuple([Val::None, exc.clone()])).await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let done_3 = block(async {
            locals.give(Val::tuple([guard.clone(), Val::None])).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            call(
                world,
                "persistence.sqlite._state.repair:_close_unpinned",
                Args::new([guard.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_3?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_copy_database_snapshot`
fn copy_database_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let destination_path = locals.take("destination_path");
        let source_connection = locals.take("source_connection");
        let destination_connection = locals.take("destination_connection");
        let deadline_seconds = Shared::of(
            call(
                world,
                "persistence.sqlite._state.repair:_repair_snapshot_timeout_seconds",
                Args::new([source_path.clone()]),
            )
            .await?,
        );
        let deadline = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline_seconds.get(),
            )
            .await?,
        );
        let check_deadline = world.closure(
            "persistence.sqlite._state.repair:_copy_database_snapshot.<locals>._check_deadline",
            &[],
            copy_database_snapshot_check_deadline,
            vec![
                Param {
                    name: "_status",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_remaining",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_total",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("deadline", &deadline),
                ("deadline_seconds", &deadline_seconds),
            ],
        );
        let scope_1 = call(world, "contextlib:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let owned = entered_3;
            let source = {
                let first_4 = source_connection.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    world
                        .call(
                            &owned,
                            "enter_context",
                            Args::new([call(
                                world,
                                "persistence.sqlite._state.repair:_repair_conn",
                                Args::new([source_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?
                }
            };
            if !destination_connection.is_none()
                && world
                    .is_true(&world.get(&destination_connection, "in_transaction").await?)
                    .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:ProgrammingError",
                        Args::new([text(
                            "SQLite repair backup destination has an active transaction",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            let destination = {
                let first_5 = destination_connection.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    world
                        .call(
                            &owned,
                            "enter_context",
                            Args::new([call(
                                world,
                                "persistence.sqlite._state.repair:_repair_conn",
                                Args::new([destination_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?
                }
            };
            world
                .call(
                    &source,
                    "backup",
                    Args::new([destination.clone()])
                        .with("pages", Val::Int(256))
                        .with("progress", check_deadline.clone())
                        .with(
                            "sleep",
                            world
                                .look_up(
                                    "persistence.sqlite._state.repair:_REPAIR_LOCK_POLL_SECONDS",
                                )
                                .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_copy_database_snapshot.<locals>._check_deadline`
fn copy_database_snapshot_check_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.shared("deadline");
        let deadline_seconds = locals.shared("deadline_seconds");
        if ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline.get(),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TimeoutError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("timed out copying SQLite repair snapshot after ");
                        shown_1 += &shown(world, &deadline_seconds.get(), ' ', ".0f").await?;
                        shown_1.push_str("s");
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

/// `persistence.sqlite._state.repair:_schema_not_built`
fn schema_not_built(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("no such table"), text("no such column")]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if contains(
                    world,
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &m,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.sqlite._state.repair:integrity_damage_is_structural`
fn integrity_damage_is_structural(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let integrity_lines = locals.take("integrity_lines");
        let master_rows = locals.take("master_rows");
        let name_by_rootpage = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &master_rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                let rp = part_4;
                let _type_ = part_5;
                let name_2 = part_6;
                if !world.is_true(&rp).await? {
                    continue;
                }
                new_1.put(
                    call(world, "builtins:int", Args::new([rp.clone()])).await?,
                    name_2.clone(),
                );
            }
            new_1.done()
        };
        let mut name = Val::None;
        let mut each_7 = Each::of(world, &integrity_lines).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let line = thing_8;
            let text_ = call(world, "builtins:str", Args::new([line.clone()])).await?;
            if world
                .is_true(
                    &world
                        .call(&text_, "startswith", Args::new([text("Freelist")]))
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
            let tree = world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.repair:_INTEGRITY_TREE_RE")
                        .await?,
                    "search",
                    Args::new([text_.clone()]),
                )
                .await?;
            if world.is_true(&tree).await? {
                name = world
                    .call(
                        &name_by_rootpage,
                        "get",
                        Args::new([
                            call(
                                world,
                                "builtins:int",
                                Args::new([world
                                    .call(&tree, "group", Args::new([Val::Int(1)]))
                                    .await?]),
                            )
                            .await?,
                            text(""),
                        ]),
                    )
                    .await?;
                if world.is_true(&name).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.repair:_FTS_OBJECT_RE")
                                        .await?,
                                    "fullmatch",
                                    Args::new([name.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    return Ok(Val::Bool(true));
                }
            }
            let missing = world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.repair:_INTEGRITY_MISSING_INDEX_RE")
                        .await?,
                    "search",
                    Args::new([text_.clone()]),
                )
                .await?;
            if world.is_true(&missing).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("persistence.sqlite._state.repair:_FTS_OBJECT_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([world
                                    .call(&missing, "group", Args::new([Val::Int(1)]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite._state.repair:state_db_has_structural_damage`
fn state_db_has_structural_damage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut conn = Val::None;
        let mut done_1 = block(async {
            let connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            conn = world
                .call(
                    &connect_tracked,
                    "__call__",
                    Args::new([call(
                        world,
                        "persistence.sqlite._state.repair:read_only_db_uri",
                        Args::new([db_path.clone()]),
                    )
                    .await?])
                    .with("uri", Val::Bool(true))
                    .with("timeout", Val::Float(1.0))
                    .with("tracking_path", db_path.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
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
        let mut master_rows = Val::None;
        let mut lines = Val::None;
        let mut done_3 = block(async {
master_rows = list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT rootpage, type, name FROM sqlite_master WHERE rootpage > 0")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let r = thing_6;
all_4.push(call(world, "builtins:tuple", Args::new([r.clone()])).await?);
}
all_4 });
lines = list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("PRAGMA integrity_check")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let r = thing_9;
all_7.push(call(world, "builtins:str", Args::new([item(world, &r, &Val::Int(0)).await?])).await?);
}
all_7 });
Ok(Flow::Next)
}).await;
        if let Err(error_10) = &done_3 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(
                world,
                &error_10,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "persistence.sqlite._state.repair:integrity_damage_is_structural",
            Args::new([
                call(
                    world,
                    "itertools:chain.from_iterable",
                    Args::new([list({
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(world, &lines).await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let line = thing_14;
                            all_12.push(world.call(&line, "splitlines", Args::default()).await?);
                        }
                        all_12
                    })]),
                )
                .await?,
                master_rows.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._state.repair:_ProbeFailure.__new__`
fn probe_failure_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let text_ = locals.take("text");
        let exc = locals.take("exc");
        let reason = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.sqlite._state.repair:_ProbeFailure"),
                        cls.clone(),
                    ]),
                )
                .await?,
                "__new__",
                Args::new([cls.clone(), text_.clone()]),
            )
            .await?;
        world
            .set(
                &reason,
                "sqlite_errorcode",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([exc.clone(), text("sqlite_errorcode"), Val::Int(0)]),
                )
                .await?,
            )
            .await?;
        Ok(reason.clone())
    })
}

/// `persistence.sqlite._state.repair:_ProbeFailure.__getnewargs_ex__`
fn probe_failure_getnewargs_ex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            Val::tuple([
                call(world, "builtins:str", Args::new([this.clone()])).await?,
                call(world, "sqlite3:Error", Args::default()).await?,
            ]),
            NewDict::default().done(),
        ]))
    })
}

/// `persistence.sqlite._state.repair:_is_temporary_file_failure`
fn is_temporary_file_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failure = locals.take("failure");
        Ok({
            let first_1 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.repair:_TEMPORARY_FILE_FAILURE_CODES")
                        .await?,
                    &op(
                        world,
                        Op::And,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([failure.clone(), text("sqlite_errorcode"), Val::Int(0)]),
                        )
                        .await?,
                        &Val::Int(255),
                    )
                    .await?,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite._state.repair:is_disk_full_error",
                    Args::new([failure.clone()]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite._state.repair:_retired_cjk_snapshot_health`
fn retired_cjk_snapshot_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let conn = locals.take("conn");
        let drop_retired_cjk_index = world
            .look_up("persistence.sqlite._schema:drop_retired_cjk_index")
            .await?;
        let mut exc = Val::None;
        let mut reason = Val::None;
        let mut done_1 = block(async {
let scope_2 = call(world, "tempfile:TemporaryDirectory", Args::default().with("prefix", text("hermes-cjk-probe-"))).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let tmp = entered_4;
let snapshot = op(world, Op::Div, &call(world, "persistence.sqlite._state.repair:Path", Args::new([tmp.clone()])).await?, &text("state.db")).await?;
let mut probe = Val::None;
let mut done_5 = block(async {
call(world, "persistence.sqlite._state.repair:_copy_database_snapshot", Args::new([db_path.clone(), snapshot.clone()]).with("source_connection", conn.clone())).await?;
probe = call(world, "persistence.sqlite._state.repair:_connect_repair_durable", Args::new([snapshot.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_5 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.look_up("sqlite3:Error").await?).await? {
exc = Val::from(error_6.clone());
done_5 = block(async {
if contains(world, &Val::tuple([text("SQLITE_CORRUPT"), text("SQLITE_NOTADB")]), &call(world, "builtins:getattr", Args::new([exc.clone(), text("sqlite_errorname"), Val::None])).await?).await? {
return Err(error_6.clone());
}
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:HealthCheckUnavailable", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("could not make the probe copy (");
shown_7 += &shown(world, &exc, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }])).await?));
}).await;
}
}
match done_5? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let scope_8 = call(world, "contextlib:closing", Args::new([probe.clone()])).await?;
enter(world, &scope_8).await?;
let done_9 = block(async {
let mut done_10 = block(async {
world.call(&drop_retired_cjk_index, "__call__", Args::new([world.call(&probe, "cursor", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_10 {
let error_11 = error_11.clone();
if takes(world, &error_11, &world.look_up("sqlite3:Error").await?).await? {
exc = Val::from(error_11.clone());
done_10 = block(async {
if world.is_true(&call(world, "persistence.sqlite._state.repair:_is_temporary_file_failure", Args::new([exc.clone()])).await?).await? {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:HealthCheckUnavailable", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("the probe copy failed (");
shown_12 += &shown(world, &exc, ' ', "").await?;
shown_12.push_str(")");
Val::from(shown_12) }])).await?));
}
return Ok(Flow::Return(call(world, "builtins:str", Args::new([exc.clone()])).await?));
}).await;
}
}
match done_10? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_8, done_9).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let mut done_13 = block(async {
reason = call(world, "persistence.sqlite._state.repair:_db_opens_cleanly", Args::new([snapshot.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_14) = &done_13 {
let error_14 = error_14.clone();
if takes(world, &error_14, &world.look_up("sqlite3:Error").await?).await? {
exc = Val::from(error_14.clone());
done_13 = block(async {
if world.is_true(&call(world, "persistence.sqlite._state.repair:_is_temporary_file_failure", Args::new([exc.clone()])).await?).await? {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:HealthCheckUnavailable", Args::new([{ let mut shown_15 = String::new();
shown_15.push_str("the probe copy failed (");
shown_15 += &shown(world, &exc, ' ', "").await?;
shown_15.push_str(")");
Val::from(shown_15) }])).await?));
}
return Err(error_14.clone());
}).await;
}
}
match done_13? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        if let Err(error_16) = &done_1 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_16.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite._state.repair:HealthCheckUnavailable",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("could not make the probe copy (");
                                shown_17 += &shown(world, &exc, ' ', "").await?;
                                shown_17.push_str(")");
                                Val::from(shown_17)
                            }]),
                        )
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
        if !reason.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._state.repair:_is_temporary_file_failure",
                        Args::new([reason.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return call(
                world,
                "persistence.sqlite._state.repair:HealthCheckUnavailable",
                Args::new([{
                    let mut shown_18 = String::new();
                    shown_18.push_str("the probe copy failed (");
                    shown_18 += &shown(world, &reason, ' ', "").await?;
                    shown_18.push_str(")");
                    Val::from(shown_18)
                }]),
            )
            .await;
        }
        Ok(reason.clone())
    })
}

/// `persistence.sqlite._state.repair:_install_integrity_check_lease`
fn install_integrity_check_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let phase = locals.shared("phase");
        let deadline_at = locals.shared("deadline_at");
        let renew = Shared::of(
            world
                .look_up("hermes_startup_watchdog:report_startup_progress")
                .await?,
        );
        world
            .call(
                &renew.get(),
                "__call__",
                Args::new([world
                    .look_up("persistence.sqlite._state.repair:_INTEGRITY_CHECK_LEASE_S")
                    .await?])
                .with("phase", phase.get()),
            )
            .await?;
        let last_renew = Shared::of(call(world, "time:monotonic", Args::default()).await?);
        let on_progress = world.closure(
            "persistence.sqlite._state.repair:_install_integrity_check_lease.<locals>._on_progress",
            &[],
            install_integrity_check_lease_on_progress,
            vec![],
            &[
                ("deadline_at", &deadline_at),
                ("last_renew", &last_renew),
                ("phase", &phase),
                ("renew", &renew),
            ],
        );
        world
            .call(
                &conn,
                "set_progress_handler",
                Args::new([
                    on_progress.clone(),
                    world
                        .look_up("persistence.sqlite._state.repair:_INTEGRITY_CHECK_PROGRESS_OPS")
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_install_integrity_check_lease.<locals>._on_progress`
fn install_integrity_check_lease_on_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline_at = locals.shared("deadline_at");
        let last_renew = locals.shared("last_renew");
        let phase = locals.shared("phase");
        let renew = locals.shared("renew");
        let now = call(world, "time:monotonic", Args::default()).await?;
        if ordered(
            world,
            &op(world, Op::Sub, &now, &last_renew.get()).await?,
            &world
                .look_up("persistence.sqlite._state.repair:_INTEGRITY_CHECK_LEASE_RENEW_S")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            last_renew.set(now.clone());
            world
                .call(
                    &renew.get(),
                    "__call__",
                    Args::new([world
                        .look_up("persistence.sqlite._state.repair:_INTEGRITY_CHECK_LEASE_S")
                        .await?])
                    .with("phase", phase.get()),
                )
                .await?;
        }
        if !deadline_at.get().is_none()
            && (ordered(world, &now, &deadline_at.get(), std::cmp::Ordering::is_ge).await?)
        {
            return Ok(Val::Int(1));
        }
        Ok(Val::Int(0))
    })
}

/// `persistence.sqlite._state.repair:_integrity_check_lease`
fn integrity_check_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let phase = locals.shared("phase");
        let deadline_at = locals.take("deadline_at");
        let renew = Shared::of(
            world
                .look_up("hermes_startup_watchdog:report_startup_progress")
                .await?,
        );
        call(
            world,
            "persistence.sqlite._state.repair:_install_integrity_check_lease",
            Args::new([conn.clone()])
                .with("phase", phase.get())
                .with("deadline_at", deadline_at.clone()),
        )
        .await?;
        let stop = Shared::of(call(world, "threading:Event", Args::default()).await?);
        let interval = Shared::of(
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.005),
                    call(
                        world,
                        "builtins:float",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite._state.repair:_INTEGRITY_CHECK_LEASE_RENEW_S",
                            )
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
        );
        let heartbeat = world.closure(
            "persistence.sqlite._state.repair:_integrity_check_lease.<locals>._heartbeat",
            &[],
            integrity_check_lease_heartbeat,
            vec![],
            &[
                ("interval", &interval),
                ("phase", &phase),
                ("renew", &renew),
                ("stop", &stop),
            ],
        );
        let thread = call(
            world,
            "threading:Thread",
            Args::default()
                .with("target", heartbeat.clone())
                .with("name", {
                    let mut shown_1 = String::new();
                    shown_1.push_str("sqlite-lease-");
                    shown_1 += &shown(world, &phase.get(), ' ', "").await?;
                    Val::from(shown_1)
                })
                .with("daemon", Val::Bool(true)),
        )
        .await?;
        world.call(&thread, "start", Args::default()).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&stop.get(), "set", Args::default()).await?;
            world
                .call(
                    &thread,
                    "join",
                    Args::default().with("timeout", Val::Float(1.0)),
                )
                .await?;
            world
                .call(
                    &conn,
                    "set_progress_handler",
                    Args::new([Val::None, Val::Int(0)]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_2?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_integrity_check_lease.<locals>._heartbeat`
fn integrity_check_lease_heartbeat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interval = locals.shared("interval");
        let phase = locals.shared("phase");
        let renew = locals.shared("renew");
        let stop = locals.shared("stop");
        while !(world
            .is_true(
                &world
                    .call(&stop.get(), "wait", Args::new([interval.get()]))
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &renew.get(),
                    "__call__",
                    Args::new([world
                        .look_up("persistence.sqlite._state.repair:_INTEGRITY_CHECK_LEASE_S")
                        .await?])
                    .with("phase", phase.get()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_db_opens_cleanly`
fn db_opens_cleanly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let is_fts5_unavailable_error = world
            .look_up("persistence.sqlite._schema:_is_fts5_unavailable_error")
            .await?;
        let retired_cjk_index_present = world
            .look_up("persistence.sqlite._schema:retired_cjk_index_present")
            .await?;
        let conn = call(
            world,
            "persistence.sqlite._state.repair:_connect_repair_durable",
            Args::new([db_path.clone()]),
        )
        .await?;
        let mut exc = Val::None;
        let mut done_1 = block(async {
let scope_2 = call(world, "contextlib:closing", Args::new([conn.clone()])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
world.call(&world.call(&conn, "execute", Args::new([text("PRAGMA journal_mode")])).await?, "fetchone", Args::default()).await?;
if world.is_true(&world.call(&retired_cjk_index_present, "__call__", Args::new([world.call(&conn, "cursor", Args::default()).await?])).await?).await? {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_retired_cjk_snapshot_health", Args::new([db_path.clone(), conn.clone()])).await?));
}
let mut rows = Val::None;
let scope_4 = call(world, "persistence.sqlite._state.repair:_integrity_check_lease", Args::new([conn.clone()]).with("phase", world.look_up("persistence.sqlite._state.repair:_REPAIR_INTEGRITY_CHECK_LEASE_PHASE").await?)).await?;
enter(world, &scope_4).await?;
let done_5 = block(async {
rows = world.call(&world.call(&conn, "execute", Args::new([text("PRAGMA integrity_check")])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_4, done_5).await?;
let problems = list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &rows).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
if !(world.is_true(&r).await? && (!equal(world, &world.call(&call(world, "builtins:str", Args::new([item(world, &r, &Val::Int(0)).await?])).await?, "lower", Args::default()).await?, &text("ok")).await?)) { continue; }
all_6.push(call(world, "builtins:str", Args::new([item(world, &r, &Val::Int(0)).await?])).await?);
}
all_6 });
if world.is_true(&problems).await? {
return Ok(Flow::Return(world.call(&text("; "), "join", Args::new([item(world, &problems, &slice(world, Val::None, Val::Int(3), Val::None).await?).await?])).await?));
}
world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*) FROM sessions")])).await?, "fetchone", Args::default()).await?;
let mut fts_table = Val::None;
let mut each_9 = Each::of(world, &world.look_up("persistence.sqlite._state.repair:_FTS_TABLES").await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
fts_table = thing_10;
let mut done_11 = block(async {
world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT 1 FROM ");
shown_12 += &shown(world, &fts_table, ' ', "").await?;
shown_12.push_str(" WHERE ");
shown_12 += &shown(world, &fts_table, ' ', "").await?;
shown_12.push_str(" MATCH '\"\"' LIMIT 1");
Val::from(shown_12) }])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_13) = &done_11 {
let error_13 = error_13.clone();
if takes(world, &error_13, &world.look_up("sqlite3:DatabaseError").await?).await? {
exc = Val::from(error_13.clone());
done_11 = block(async {
if !(world.is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?).await? && (world.is_true(&world.call(&is_fts5_unavailable_error, "__call__", Args::new([exc.clone()])).await?).await? || world.is_true(&call(world, "persistence.sqlite._state.repair:_schema_not_built", Args::new([exc.clone()])).await?).await?)) {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_ProbeFailure", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("fts5 read probe failed on ");
shown_14 += &shown(world, &fts_table, ' ', "").await?;
shown_14.push_str(": ");
shown_14 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_14) }, exc.clone()])).await?));
}
Ok(Flow::Next)
}).await;
}
}
match done_11? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
}
let probe_session_id = { let mut shown_15 = String::new();
shown_15.push_str("_hermes_fts_health_probe_");
shown_15 += &shown(world, &call(world, "time:time_ns", Args::default()).await?, ' ', "").await?;
Val::from(shown_15) };
let mut done_16 = block(async {
if !(world.is_true(&world.get(&conn, "in_transaction").await?).await?) {
world.call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")])).await?;
}
world.call(&conn, "execute", Args::new([text("INSERT INTO sessions (id, source, started_at) VALUES (?, ?, ?)"), Val::tuple([probe_session_id.clone(), text("_health_probe"), call(world, "time:time", Args::default()).await?])])).await?;
world.call(&conn, "execute", Args::new([text("INSERT INTO messages (session_id, role, content, timestamp) VALUES (?, ?, ?, ?)"), Val::tuple([probe_session_id.clone(), text("user"), text("_fts_health_probe"), call(world, "time:time", Args::default()).await?])])).await?;
let mut each_17 = Each::of(world, &world.look_up("persistence.sqlite._state.repair:_FTS_TABLES").await?).await?;
while let Some(thing_18) = each_17.next(world).await? {
fts_table = thing_18;
let mut done_19 = block(async {
world.call(&conn, "execute", Args::new([{ let mut shown_20 = String::new();
shown_20.push_str("INSERT INTO ");
shown_20 += &shown(world, &fts_table, ' ', "").await?;
shown_20.push_str("(");
shown_20 += &shown(world, &fts_table, ' ', "").await?;
shown_20.push_str(") VALUES('flush')");
Val::from(shown_20) }])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_21) = &done_19 {
let error_21 = error_21.clone();
if takes(world, &error_21, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_21.clone());
done_19 = block(async {
if !(world.is_true(&world.call(&is_fts5_unavailable_error, "__call__", Args::new([exc.clone()])).await?).await? || world.is_true(&call(world, "persistence.sqlite._state.repair:_schema_not_built", Args::new([exc.clone()])).await?).await?) {
return Err(error_21.clone());
}
Ok(Flow::Next)
}).await;
}
}
done_19?;
}
Ok(Flow::Next)
}).await;
if let Err(error_22) = &done_16 {
let error_22 = error_22.clone();
if takes(world, &error_22, &world.look_up("sqlite3:DatabaseError").await?).await? {
exc = Val::from(error_22.clone());
done_16 = block(async {
if world.is_true(&call(world, "persistence.sqlite._state.repair:_schema_not_built", Args::new([exc.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_ProbeFailure", Args::new([{ let mut shown_23 = String::new();
shown_23.push_str("fts5 write probe failed: ");
shown_23 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_23) }, exc.clone()])).await?));
}).await;
}
}
block(async {
let scope_25 = call(world, "contextlib:suppress", Args::new([world.look_up("sqlite3:Error").await?])).await?;
enter(world, &scope_25).await?;
let done_26 = block(async {
world.call(&conn, "execute", Args::new([text("ROLLBACK")])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_25, done_26).await?;
Ok(Flow::Next)
}).await?;
match done_16? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
return Ok(Flow::Return(Val::None));
}).await;
match leave(world, &scope_2, done_3).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        if let Err(error_27) = &done_1 {
            let error_27 = error_27.clone();
            if takes(
                world,
                &error_27,
                &Val::tuple([
                    world.look_up("sqlite3:DatabaseError").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_27.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite._state.repair:_ProbeFailure",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                exc.clone(),
                            ]),
                        )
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

/// `persistence.sqlite._state.repair:_live_writer_holds_db`
fn live_writer_holds_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let state_holders = world.look_up("persistence.sqlite._state.holders").await?;
        world
            .call(
                &state_holders,
                "live_writer_holds_db",
                Args::new([db_path.clone()]).with(
                    "connect_repair_durable",
                    world
                        .look_up("persistence.sqlite._state.repair:_connect_repair_durable")
                        .await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite._state.repair:_repair_skip`
fn repair_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let report = locals.take("report");
        let verb = locals.take("verb");
        let error = locals.take("error");
        let exc = locals.take("exc");
        if !exc.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._state.repair:_repair_failure_consumes_attempt",
                        Args::new([exc.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            put_item(world, &report, &text("_repair_attempted"), Val::Bool(true)).await?;
        }
        put_item(world, &report, &text("error"), error.clone()).await?;
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.repair:logger")
                    .await?,
                "error",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("state.db repair ");
                        shown_1 += &shown(world, &verb, ' ', "").await?;
                        shown_1.push_str(": %s");
                        Val::from(shown_1)
                    },
                    error.clone(),
                ]),
            )
            .await?;
        Ok(report.clone())
    })
}

/// `persistence.sqlite._state.repair:repair_state_db_schema`
fn repair_state_db_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut db_path = locals.take("db_path");
        let backup = locals.take("backup");
        let report = {
            let new_1 = NewDict::default();
            new_1.put(text("repaired"), Val::Bool(false));
            new_1.put(text("strategy"), Val::None);
            new_1.put(text("backup_path"), Val::None);
            new_1.put(text("error"), Val::None);
            new_1.done()
        };
        call(
            world,
            "persistence.sqlite._state.repair:report_startup_progress",
            Args::new([Val::Float(900.0)]).with("phase", text("state_db_repair")),
        )
        .await?;
        db_path = call(
            world,
            "persistence.sqlite._state.repair:Path",
            Args::new([db_path.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&db_path, "exists", Args::default()).await?)
            .await?)
        {
            put_item(world, &report, &text("error"), {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &db_path, ' ', "").await?;
                shown_2.push_str(" does not exist");
                Val::from(shown_2)
            })
            .await?;
            return Ok(report.clone());
        }
        let mut result = Val::None;
        let scope_3 = call(
            world,
            "persistence.sqlite._state.repair:_cross_process_repair_lock",
            Args::new([db_path.clone()]),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let holding_lock = entered_5;
if !world.is_true(&holding_lock).await? {
if call(world, "persistence.sqlite._state.repair:_db_opens_cleanly", Args::new([db_path.clone()])).await?.is_none() {
let [part_6, part_7] = unpack(world, &Val::tuple([Val::Bool(true), text("repaired_by_other_process")])).await?;
put_item(world, &report, &text("repaired"), part_6).await?;
put_item(world, &report, &text("strategy"), part_7).await?;
}
else {
put_item(world, &report, &text("error"), text("could not obtain the state.db repair lock (held by another process, or the lock file was unopenable); skipped schema surgery to avoid racing a concurrent repairer")).await?;
}
return Ok(Flow::Return(report.clone()));
}
result = report.clone();
if world.is_true(&call(world, "persistence.sqlite._state.repair:_persistent_repair_attempts_exhausted", Args::new([db_path.clone()])).await?).await? {
call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("skipped"), call(world, "persistence.sqlite._state.repair:_persistent_repair_exhausted_error", Args::new([db_path.clone()])).await?])).await?;
} else if world.is_true(&call(world, "persistence.sqlite._state.repair:_live_writer_holds_db", Args::new([db_path.clone()])).await?).await? {
call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("skipped"), text("a live writer still holds state.db; skipped schema surgery to avoid tearing b-tree pages under a concurrent writer. Stop the gateway (hermes gateway stop) and retry.")])).await?;
}
else {
let before_mode = call(world, "persistence.sqlite._state.repair:_probe_journal_mode_for_repair", Args::new([db_path.clone()])).await?;
result = call(world, "persistence.sqlite._state.repair:_repair_state_db_schema_locked", Args::new([db_path.clone()]).with("backup", backup.clone()).with("report", report.clone()).with("journal_mode_before", before_mode.clone())).await?;
if world.is_true(&world.call(&result, "get", Args::new([text("repaired")])).await?).await? {
put_item(world, &result, &text("journal_mode_before"), before_mode.clone()).await?;
}
}
if world.is_true(&world.call(&result, "pop", Args::new([text("_repair_attempted"), Val::Bool(false)])).await?).await? || world.is_true(&world.call(&result, "get", Args::new([text("repaired")])).await?).await? {
call(world, "persistence.sqlite._state.repair:_record_repair_outcome", Args::new([db_path.clone()]).with("repaired", call(world, "builtins:bool", Args::new([world.call(&result, "get", Args::new([text("repaired")])).await?])).await?)).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite._state.repair:_probe_journal_mode_for_repair`
fn probe_journal_mode_for_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let on_disk_journal_mode = world
            .look_up("sqlite_support:_on_disk_journal_mode")
            .await?;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite._state.repair:_repair_conn",
                Args::new([db_path.clone()]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(&on_disk_journal_mode, "__call__", Args::new([conn.clone()]))
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_restore_journal_mode_after_repair`
fn restore_journal_mode_after_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let before_mode = locals.take("before_mode");
        let conn = locals.take("conn");
        let apply_wal_with_fallback = world
            .look_up("sqlite_support:apply_wal_with_fallback")
            .await?;
        let mut done_1 = block(async {
let mut after = Val::None;
if conn.is_none() {
let scope_2 = call(world, "persistence.sqlite._state.repair:_repair_conn", Args::new([db_path.clone()])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let owned = entered_4;
after = world.call(&apply_wal_with_fallback, "__call__", Args::new([owned.clone()]).with("db_label", world.get(&db_path, "name").await?)).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
}
else {
after = world.call(&apply_wal_with_fallback, "__call__", Args::new([conn.clone()]).with("db_label", world.get(&db_path, "name").await?)).await?;
}
if world.is_true(&before_mode).await? && (!equal(world, &after, &before_mode).await?) {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("state.db repair changed journal_mode %r -> %r (pre-surgery probe %r; restore resolved through apply_wal_with_fallback per database.journal_mode and the WAL-reset gate)"), before_mode.clone(), after.clone(), before_mode.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("state.db repair at %s: post-surgery journal-mode restore failed (%s); verify with PRAGMA journal_mode on the next open"), db_path.clone(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_repair_state_db_schema_locked`
fn repair_state_db_schema_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let backup = locals.take("backup");
        let report = locals.take("report");
        let journal_mode_before = locals.take("journal_mode_before");
        let scratch = world
            .call(
                &db_path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
                    shown_1.push_str(".repair-scratch");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let mut cleanup_error = Val::None;
        if !{
            cleanup_error = call(
                world,
                "persistence.sqlite._state.repair:_unlink_db_triple",
                Args::new([scratch.clone()]),
            )
            .await?;
            cleanup_error.clone()
        }
        .is_none()
        {
            return call(
                world,
                "persistence.sqlite._state.repair:_repair_skip",
                Args::new([report.clone(), text("aborted"), {
                    let mut shown_2 = String::new();
                    shown_2.push_str(
                        "could not remove a stale repair snapshot before probing state.db: ",
                    );
                    shown_2 += &shown(world, &cleanup_error, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await;
        }
        let reason = call(
            world,
            "persistence.sqlite._state.repair:_db_opens_cleanly",
            Args::new([db_path.clone()]),
        )
        .await?;
        if reason.is_none() {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([Val::Bool(true), text("already_healthy")]),
            )
            .await?;
            put_item(world, &report, &text("repaired"), part_3).await?;
            put_item(world, &report, &text("strategy"), part_4).await?;
            return Ok(report.clone());
        }
        if world
            .is_instance(
                &reason,
                &world
                    .look_up("persistence.sqlite._state.repair:HealthCheckUnavailable")
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "persistence.sqlite._state.repair:_repair_skip",
                Args::new([report.clone(), text("aborted"), {
                    let mut shown_5 = String::new();
                    shown_5.push_str("could not check state.db before repair: ");
                    shown_5 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await;
        }
        if world.is_true(&backup).await? {
            let [part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.repair:_backup_db_file",
                    Args::new([db_path.clone()]),
                )
                .await?,
            )
            .await?;
            let bpath = part_6;
            let backup_error = part_7;
            put_item(
                world,
                &report,
                &text("backup_path"),
                if world.is_true(&bpath).await? {
                    call(world, "builtins:str", Args::new([bpath.clone()])).await?
                } else {
                    Val::None
                },
            )
            .await?;
            if bpath.is_none() {
                return call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("aborted"), { let mut shown_8 = String::new();
shown_8.push_str("pre-repair backup refused; aborting schema repair to avoid mutating the only copy of the damaged DB: ");
shown_8 += &shown(world, &backup_error, ' ', "").await?;
Val::from(shown_8) }])).await;
            }
        }
        let scope_9 = call(
            world,
            "persistence.sqlite._state.repair:_exclusive_repair_db_guard",
            Args::new([db_path.clone()]),
        )
        .await?;
        let entered_11 = enter(world, &scope_9).await?;
        let done_10 = block(async {
let [part_12, part_13] = unpack(world, &entered_11).await?;
let live_guard = part_12;
let guard_error = part_13;
if live_guard.is_none() {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("skipped"), { let mut shown_14 = String::new();
shown_14.push_str("could not acquire exclusive state.db repair ownership; skipped schema surgery to avoid overwriting a concurrent writer. Stop the gateway and retry: ");
shown_14 += &shown(world, &guard_error, ' ', "").await?;
Val::from(shown_14) }]).with("exc", guard_error.clone())).await?));
}
let mut space_error = Val::None;
if !{ space_error = call(world, "persistence.sqlite._state.repair:_repair_scratch_space_error", Args::new([db_path.clone()])).await?; space_error.clone() }.is_none() {
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("aborted"), space_error.clone()])).await?));
}
let mut exc = Val::None;
let mut done_15 = block(async {
call(world, "persistence.sqlite._state.repair:_copy_database_snapshot", Args::new([db_path.clone(), scratch.clone()]).with("source_connection", live_guard.clone())).await?;
Ok(Flow::Next)
}).await;
if let Err(error_16) = &done_15 {
let error_16 = error_16.clone();
if takes(world, &error_16, &Val::tuple([world.name("builtins:OSError")?, world.look_up("sqlite3:Error").await?, world.name("builtins:TimeoutError")?])).await? {
exc = Val::from(error_16.clone());
done_15 = block(async {
call(world, "persistence.sqlite._state.repair:_unlink_db_triple", Args::new([scratch.clone()])).await?;
return Ok(Flow::Return(call(world, "persistence.sqlite._state.repair:_repair_skip", Args::new([report.clone(), text("aborted"), { let mut shown_17 = String::new();
shown_17.push_str("could not stage a complete SQLite repair snapshot of ");
shown_17 += &shown(world, &db_path, ' ', "").await?;
shown_17.push_str(": ");
shown_17 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_17) }]).with("exc", exc.clone())).await?));
}).await;
}
}
match done_15? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let done_18 = block(async {
put_item(world, &report, &text("_repair_attempted"), Val::Bool(true)).await?;
call(world, "persistence.sqlite._state.repair:_run_repair_strategies", Args::new([scratch.clone(), report.clone()])).await?;
if world.is_true(&world.call(&report, "get", Args::new([text("repaired")])).await?).await? {
let mut done_19 = block(async {
call(world, "persistence.sqlite._state.repair:_copy_database_snapshot", Args::new([scratch.clone(), db_path.clone()]).with("destination_connection", live_guard.clone())).await?;
Ok(Flow::Next)
}).await;
if let Err(error_20) = &done_19 {
let error_20 = error_20.clone();
if takes(world, &error_20, &Val::tuple([world.name("builtins:OSError")?, world.look_up("sqlite3:Error").await?, world.name("builtins:TimeoutError")?])).await? {
exc = Val::from(error_20.clone());
done_19 = block(async {
world.call(&report, "update", Args::default().with("repaired", Val::Bool(false)).with("strategy", Val::None).with("_repair_attempted", call(world, "persistence.sqlite._state.repair:_repair_failure_consumes_attempt", Args::new([exc.clone()])).await?)).await?;
put_item(world, &report, &text("error"), { let mut shown_21 = String::new();
shown_21.push_str("repaired snapshot could not be promoted transactionally: ");
shown_21 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_21) }).await?;
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "error", Args::new([text("state.db repair promotion failed: %s"), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
} else if matches!(done_19, Ok(Flow::Next)) {
done_19 = block(async {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("state.db repaired via '%s' and promoted transactionally: %s"), world.call(&report, "get", Args::new([text("strategy")])).await?, db_path.clone()])).await?;
call(world, "persistence.sqlite._state.repair:_restore_journal_mode_after_repair", Args::new([db_path.clone(), journal_mode_before.clone()]).with("conn", live_guard.clone())).await?;
Ok(Flow::Next)
}).await;
}
done_19?;
}
if !(world.is_true(&world.call(&report, "get", Args::new([text("repaired")])).await?).await?) {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "error", Args::new([text("state.db schema repair could not recover %s automatically (no committed canonical data was modified or lost; backup: %s); manual restore from backup may be required."), db_path.clone(), item(world, &report, &text("backup_path")).await?])).await?;
}
return Ok(Flow::Return(report.clone()));
}).await;
block(async {
if !{ cleanup_error = call(world, "persistence.sqlite._state.repair:_unlink_db_triple", Args::new([scratch.clone()])).await?; cleanup_error.clone() }.is_none() {
world.call(&world.look_up("persistence.sqlite._state.repair:logger").await?, "warning", Args::new([text("Could not remove state.db repair snapshot after repair: %s"), cleanup_error.clone()])).await?;
}
Ok(Flow::Next)
}).await?;
match done_18? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_9, done_10).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_unlink_db_triple`
fn unlink_db_triple(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let failures = list(vec![]);
        let mut attempt = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(path.clone());
                all_3.extend(
                    world
                        .items(
                            &call(
                                world,
                                "persistence.sqlite._state.repair:_sidecars",
                                Args::new([path.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let victim = thing_2;
            let mut each_4 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(10)])).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                attempt = thing_5;
                let mut done_6 = block(async {
                    world
                        .call(
                            &victim,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_7.clone());
                        done_6 = block(async {
                            if world
                                .is_instance(&exc, &world.name("builtins:PermissionError")?)
                                .await?
                                && world
                                    .is_true(
                                        &world
                                            .look_up("persistence.sqlite._state.repair:_IS_WINDOWS")
                                            .await?,
                                    )
                                    .await?
                                && (ordered(
                                    world,
                                    &attempt,
                                    &Val::Int(9),
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?)
                            {
                                call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
                                return Ok(Flow::Continue);
                            }
                            world
                                .call(
                                    &failures,
                                    "append",
                                    Args::new([{
                                        let mut shown_8 = String::new();
                                        shown_8 += &shown(world, &victim, ' ', "").await?;
                                        shown_8.push_str(": ");
                                        shown_8 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_8)
                                    }]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
                break;
            }
        }
        Ok({
            let first_9 = world
                .call(&text("; "), "join", Args::new([failures.clone()]))
                .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                Val::None
            }
        })
    })
}

/// `persistence.sqlite._state.repair:_edit_sqlite_master`
fn edit_sqlite_master(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let edit = locals.take("edit");
        world
            .call(
                &conn,
                "execute",
                Args::new([text("PRAGMA writable_schema=ON")]),
            )
            .await?;
        if world
            .is_true(&world.call(&edit, "__call__", Args::default()).await?)
            .await?
        {
            call(
                world,
                "persistence.sqlite._state.repair:_bump_schema_cookie",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text("PRAGMA writable_schema=OFF")]),
            )
            .await?;
        world.call(&conn, "commit", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_strategy_rebuild_fts`
fn strategy_rebuild_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._state.repair:_FTS_TABLES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table_name = thing_2;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("sqlite3:OperationalError").await?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("INSERT INTO ");
                            shown_5 += &shown(world, &table_name, ' ', "").await?;
                            shown_5.push_str("(");
                            shown_5 += &shown(world, &table_name, ' ', "").await?;
                            shown_5.push_str(") VALUES('rebuild')");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_strategy_reindex`
fn strategy_reindex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "persistence.sqlite._state.repair:_reapply_durability_barriers",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(&conn, "execute", Args::new([text("REINDEX")]))
            .await?;
        world.call(&conn, "commit", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_strategy_dedup_schema`
fn strategy_dedup_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let dedup = world.closure(
            "persistence.sqlite._state.repair:_strategy_dedup_schema.<locals>._dedup",
            &[],
            strategy_dedup_schema_dedup,
            vec![],
            &[("conn", &conn)],
        );
        call(
            world,
            "persistence.sqlite._state.repair:_edit_sqlite_master",
            Args::new([conn.get(), dedup.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_strategy_dedup_schema.<locals>._dedup`
fn strategy_dedup_schema_dedup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let dupes = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT type, name, COUNT(*) AS c, MIN(rowid) AS keep FROM sqlite_master GROUP BY type, name HAVING c > 1")])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(world, &dupes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let type_ = part_3;
            let name = part_4;
            let _count = part_5;
            let keep = part_6;
            world.call(&conn.get(), "execute", Args::new([text("DELETE FROM sqlite_master WHERE type IS ? AND name IS ? AND rowid <> ?"), Val::tuple([type_.clone(), name.clone(), keep.clone()])])).await?;
        }
        call(world, "builtins:bool", Args::new([dupes.clone()])).await
    })
}

/// `persistence.sqlite._state.repair:_strategy_drop_fts_vacuum`
fn strategy_drop_fts_vacuum(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        call(
            world,
            "persistence.sqlite._state.repair:_edit_sqlite_master",
            Args::new([
                conn.get(),
                world.closure(
                    "persistence.sqlite._state.repair:_strategy_drop_fts_vacuum.<locals>.<lambda>",
                    &[],
                    strategy_drop_fts_vacuum_lambda,
                    vec![],
                    &[("conn", &conn)],
                ),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._state.repair:_reapply_durability_barriers",
            Args::new([conn.get()]),
        )
        .await?;
        world
            .call(&conn.get(), "execute", Args::new([text("VACUUM")]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.repair:_strategy_drop_fts_vacuum.<locals>.<lambda>`
fn strategy_drop_fts_vacuum_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        Ok({
            let first_1 = world
                .call(
                    &conn.get(),
                    "execute",
                    Args::new([text(
                        "DELETE FROM sqlite_master WHERE name LIKE 'messages_fts%'",
                    )]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(true)
            }
        })
    })
}

/// `persistence.sqlite._state.repair:_run_repair_strategies`
fn run_repair_strategies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let report = locals.take("report");
        let mut conn = Val::None;
        let mut reason = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._state.repair:_REPAIR_STRATEGIES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let name = part_3;
            let body = part_4;
            let success_msg = part_5;
            let failure_msg = part_6;
            let mut done_7 = block(async {
                let scope_8 = call(
                    world,
                    "persistence.sqlite._state.repair:_repair_conn",
                    Args::new([db_path.clone()]),
                )
                .await?;
                let entered_10 = enter(world, &scope_8).await?;
                let done_9 = block(async {
                    conn = entered_10;
                    world
                        .call(
                            &body,
                            "__call__",
                            Args::new([conn.clone(), world.get(&db_path, "parent").await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_8, done_9).await?;
                reason = call(
                    world,
                    "persistence.sqlite._state.repair:_db_opens_cleanly",
                    Args::new([db_path.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_7 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_11.clone());
                    done_7 = block(async {
                        reason = call(world, "builtins:str", Args::new([exc.clone()])).await?;
                        if !failure_msg.is_none() {
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.repair:logger")
                                        .await?,
                                    "warning",
                                    Args::new([failure_msg.clone(), exc.clone()]),
                                )
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_7?;
            if world
                .is_instance(
                    &reason,
                    &world
                        .look_up("persistence.sqlite._state.repair:HealthCheckUnavailable")
                        .await?,
                )
                .await?
            {
                put_item(world, &report, &text("_repair_attempted"), Val::Bool(false)).await?;
                return call(
                    world,
                    "persistence.sqlite._state.repair:_repair_skip",
                    Args::new([report.clone(), text("aborted"), {
                        let mut shown_12 = String::new();
                        shown_12.push_str("could not check repaired snapshot: ");
                        shown_12 += &shown(world, &reason, ' ', "").await?;
                        Val::from(shown_12)
                    }]),
                )
                .await;
            }
            if reason.is_none() {
                let [part_13, part_14] =
                    unpack(world, &Val::tuple([Val::Bool(true), name.clone()])).await?;
                put_item(world, &report, &text("repaired"), part_13).await?;
                put_item(world, &report, &text("strategy"), part_14).await?;
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.repair:logger")
                            .await?,
                        "warning",
                        Args::new([success_msg.clone(), db_path.clone()]),
                    )
                    .await?;
                return Ok(report.clone());
            }
            if failure_msg.is_none() {
                put_item(world, &report, &text("error"), reason.clone()).await?;
            }
        }
        Ok(report.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._state.repair:_sidecars", sidecars),
    code!(
        "persistence.sqlite._state.repair:_read_offline",
        read_offline
    ),
    code!(
        "persistence.sqlite._state.repair:_read_offline.<locals>.<lambda>",
        read_offline_lambda
    ),
    code!(
        "persistence.sqlite._state.repair:_claim_repair_attempt",
        claim_repair_attempt
    ),
    code!(
        "persistence.sqlite._state.repair:_open_lock_file",
        open_lock_file
    ),
    code!("persistence.sqlite._state.repair:_msvcrt_lock", msvcrt_lock),
    code!(
        "persistence.sqlite._state.repair:_try_lock_nonblocking",
        try_lock_nonblocking
    ),
    code!(
        "persistence.sqlite._state.repair:_release_lock_handle",
        release_lock_handle
    ),
    code!(
        "persistence.sqlite._state.repair:_acquire_repair_lock_windows",
        acquire_repair_lock_windows
    ),
    code!(
        "persistence.sqlite._state.repair:_cross_process_repair_lock",
        cross_process_repair_lock
    ),
    code!(
        "persistence.sqlite._state.repair:_try_acquire_auto_maintenance_lock",
        try_acquire_auto_maintenance_lock
    ),
    code!(
        "persistence.sqlite._state.repair:_bump_schema_cookie",
        bump_schema_cookie
    ),
    code!(
        "persistence.sqlite._state.repair:_mask_volatile_header",
        mask_volatile_header
    ),
    code!(
        "persistence.sqlite._state.repair:_repair_backup_headroom_bytes",
        repair_backup_headroom_bytes
    ),
    code!("persistence.sqlite._state.repair:_disk_budget", disk_budget),
    code!(
        "persistence.sqlite._state.repair:_repair_scratch_space_error",
        repair_scratch_space_error
    ),
    code!(
        "persistence.sqlite._state.repair:_backup_free_space_error",
        backup_free_space_error
    ),
    code!(
        "persistence.sqlite._state.repair:_repair_snapshot_timeout_seconds",
        repair_snapshot_timeout_seconds
    ),
    code!(
        "persistence.sqlite._state.repair:_repair_failure_consumes_attempt",
        repair_failure_consumes_attempt
    ),
    code!(
        "persistence.sqlite._state.repair:_repair_ledger_path",
        repair_ledger_path
    ),
    code!(
        "persistence.sqlite._state.repair:_db_fingerprint",
        db_fingerprint
    ),
    code!(
        "persistence.sqlite._state.repair:_db_fingerprint.<locals>._sample",
        db_fingerprint_sample
    ),
    code!(
        "persistence.sqlite._state.repair:_backup_content_identity",
        backup_content_identity
    ),
    code!(
        "persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest",
        backup_content_identity_digest
    ),
    code!(
        "persistence.sqlite._state.repair:_backup_content_identity.<locals>._digest.<locals>.<lambda>",
        backup_content_identity_digest_lambda
    ),
    code!(
        "persistence.sqlite._state.repair:_read_repair_ledger",
        read_repair_ledger
    ),
    code!(
        "persistence.sqlite._state.repair:_persistent_repair_attempts_exhausted",
        persistent_repair_attempts_exhausted
    ),
    code!(
        "persistence.sqlite._state.repair:_persistent_repair_exhausted_error",
        persistent_repair_exhausted_error
    ),
    code!(
        "persistence.sqlite._state.repair:_record_repair_outcome",
        record_repair_outcome
    ),
    code!(
        "persistence.sqlite._state.repair:_existing_malformed_backups",
        existing_malformed_backups
    ),
    code!(
        "persistence.sqlite._state.repair:_existing_malformed_backups.<locals>.<lambda>",
        existing_malformed_backups_lambda
    ),
    code!(
        "persistence.sqlite._state.repair:_prune_malformed_backups",
        prune_malformed_backups
    ),
    code!(
        "persistence.sqlite._state.repair:_publish_backup_bundle",
        publish_backup_bundle
    ),
    code!(
        "persistence.sqlite._state.repair:_backup_db_file",
        backup_db_file
    ),
    code!(
        "persistence.sqlite._state.repair:_rw_or_vanished",
        rw_or_vanished
    ),
    code!(
        "persistence.sqlite._state.repair:preflight_db_writability",
        preflight_db_writability
    ),
    code!(
        "persistence.sqlite._state.repair:_connect_repair_durable",
        connect_repair_durable
    ),
    code!("persistence.sqlite._state.repair:_repair_conn", repair_conn),
    code!(
        "persistence.sqlite._state.repair:_reapply_durability_barriers",
        reapply_durability_barriers
    ),
    code!(
        "persistence.sqlite._state.repair:_close_unpinned",
        close_unpinned
    ),
    code!(
        "persistence.sqlite._state.repair:_open_exclusive",
        open_exclusive
    ),
    code!(
        "persistence.sqlite._state.repair:_exclusive_repair_db_guard",
        exclusive_repair_db_guard
    ),
    code!(
        "persistence.sqlite._state.repair:_copy_database_snapshot",
        copy_database_snapshot
    ),
    code!(
        "persistence.sqlite._state.repair:_copy_database_snapshot.<locals>._check_deadline",
        copy_database_snapshot_check_deadline
    ),
    code!(
        "persistence.sqlite._state.repair:_schema_not_built",
        schema_not_built
    ),
    code!(
        "persistence.sqlite._state.repair:integrity_damage_is_structural",
        integrity_damage_is_structural
    ),
    code!(
        "persistence.sqlite._state.repair:state_db_has_structural_damage",
        state_db_has_structural_damage
    ),
    code!(
        "persistence.sqlite._state.repair:_ProbeFailure.__new__",
        probe_failure_new
    ),
    code!(
        "persistence.sqlite._state.repair:_ProbeFailure.__getnewargs_ex__",
        probe_failure_getnewargs_ex
    ),
    code!(
        "persistence.sqlite._state.repair:_is_temporary_file_failure",
        is_temporary_file_failure
    ),
    code!(
        "persistence.sqlite._state.repair:_retired_cjk_snapshot_health",
        retired_cjk_snapshot_health
    ),
    code!(
        "persistence.sqlite._state.repair:_install_integrity_check_lease",
        install_integrity_check_lease
    ),
    code!(
        "persistence.sqlite._state.repair:_install_integrity_check_lease.<locals>._on_progress",
        install_integrity_check_lease_on_progress
    ),
    code!(
        "persistence.sqlite._state.repair:_integrity_check_lease",
        integrity_check_lease
    ),
    code!(
        "persistence.sqlite._state.repair:_integrity_check_lease.<locals>._heartbeat",
        integrity_check_lease_heartbeat
    ),
    code!(
        "persistence.sqlite._state.repair:_db_opens_cleanly",
        db_opens_cleanly
    ),
    code!(
        "persistence.sqlite._state.repair:_live_writer_holds_db",
        live_writer_holds_db
    ),
    code!("persistence.sqlite._state.repair:_repair_skip", repair_skip),
    code!(
        "persistence.sqlite._state.repair:repair_state_db_schema",
        repair_state_db_schema
    ),
    code!(
        "persistence.sqlite._state.repair:_probe_journal_mode_for_repair",
        probe_journal_mode_for_repair
    ),
    code!(
        "persistence.sqlite._state.repair:_restore_journal_mode_after_repair",
        restore_journal_mode_after_repair
    ),
    code!(
        "persistence.sqlite._state.repair:_repair_state_db_schema_locked",
        repair_state_db_schema_locked
    ),
    code!(
        "persistence.sqlite._state.repair:_unlink_db_triple",
        unlink_db_triple
    ),
    code!(
        "persistence.sqlite._state.repair:_edit_sqlite_master",
        edit_sqlite_master
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_rebuild_fts",
        strategy_rebuild_fts
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_reindex",
        strategy_reindex
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_dedup_schema",
        strategy_dedup_schema
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_dedup_schema.<locals>._dedup",
        strategy_dedup_schema_dedup
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_drop_fts_vacuum",
        strategy_drop_fts_vacuum
    ),
    code!(
        "persistence.sqlite._state.repair:_strategy_drop_fts_vacuum.<locals>.<lambda>",
        strategy_drop_fts_vacuum_lambda
    ),
    code!(
        "persistence.sqlite._state.repair:_run_repair_strategies",
        run_repair_strategies
    ),
];
