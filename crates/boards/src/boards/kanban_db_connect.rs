//! `hermes_cli.kanban_db_connect` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_connect:_resolve_busy_timeout_ms`
fn resolve_busy_timeout_ms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                "_env_int",
                Args::new([
                    text("HERMES_KANBAN_BUSY_TIMEOUT_MS"),
                    world
                        .look_up("hermes_cli.kanban_db_connect:DEFAULT_BUSY_TIMEOUT_MS")
                        .await?,
                ])
                .with("minimum", Val::Int(1)),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_connect:_sqlite_connect`
fn sqlite_connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let connect_tracked = world
            .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
            .await?;
        let busy_timeout_ms = call(
            world,
            "hermes_cli.kanban_db_connect:_resolve_busy_timeout_ms",
            Args::default(),
        )
        .await?;
        let conn = world
            .call(
                &connect_tracked,
                "__call__",
                Args::new([path.clone()])
                    .with("connect_fn", world.look_up("sqlite3:connect").await?)
                    .with("isolation_level", Val::None)
                    .with(
                        "timeout",
                        op(world, Op::Div, &busy_timeout_ms, &Val::Float(1000.0)).await?,
                    ),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA busy_timeout=");
                        shown_2 += &shown(world, &busy_timeout_ms, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    let scope_4 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_4).await?;
                    let done_5 = block(async {
                        world.call(&conn, "close", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_4, done_5).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(conn.clone())
    })
}

/// `hermes_cli.kanban_db_connect:_try_lock_nb`
fn try_lock_nb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
        {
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
                        world.get(&msvcrt, "LK_NBLCK").await?,
                        Val::Int(1),
                    ]),
                )
                .await?;
        } else {
            let fcntl = world.look_up("fcntl").await?;
            let mut done_1 = block(async {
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:BlockingIOError")?).await? {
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
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_connect:_unlock`
fn unlock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
        {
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
                        world.get(&msvcrt, "LK_UNLCK").await?,
                        Val::Int(1),
                    ]),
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
                        world.get(&fcntl, "LOCK_UN").await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_cross_process_init_lock`
fn cross_process_init_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let lock_path = world
            .call(
                &path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&path, "name").await?,
                    &text(".init.lock"),
                )
                .await?]),
            )
            .await?;
        let handle = Shared::of(
            world
                .call(&lock_path, "open", Args::new([text("a+b")]))
                .await?,
        );
        let mut acquired = Val::Bool(false);
        let done_1 = block(async {
let try_lock = world.closure("hermes_cli.kanban_db_connect:_cross_process_init_lock.<locals>._try_lock", &[], cross_process_init_lock_try_lock, vec![], &[("handle", &handle)]);
acquired = call(world, "hermes_cli.kanban_db_connect:poll_until", Args::new([try_lock.clone(), world.look_up("hermes_cli.kanban_db_connect:_INIT_LOCK_TIMEOUT_SECONDS").await?, world.look_up("hermes_cli.kanban_db_connect:_INIT_LOCK_POLL_SECONDS").await?])).await?;
if !world.is_true(&acquired).await? {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "warning", Args::new([text("kanban init lock for %s not acquired within %.0fs — proceeding without the cross-process lock (in-process lock + idempotent init are the correctness backstop). A stuck holder is no longer able to block this connect indefinitely (#36644)."), lock_path.clone(), world.look_up("hermes_cli.kanban_db_connect:_INIT_LOCK_TIMEOUT_SECONDS").await?])).await?;
}
locals.give(Val::None).await?;
Ok(Flow::Next)
}).await;
        let end_2 = block(async {
            let done_3 = block(async {
                if world.is_true(&acquired).await? {
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:_unlock",
                        Args::new([handle.get()]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            let end_4 = block(async {
                world.call(&handle.get(), "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_4 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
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

/// `hermes_cli.kanban_db_connect:_cross_process_init_lock.<locals>._try_lock`
fn cross_process_init_lock_try_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.shared("handle");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db_connect:_try_lock_nb",
                    Args::new([handle.get()]),
                )
                .await?,
            ));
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

/// `hermes_cli.kanban_db_connect:_dispatch_tick_lock`
fn dispatch_tick_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let lock_path = world
            .call(
                &db_path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&db_path, "name").await?,
                    &text(".dispatch.lock"),
                )
                .await?]),
            )
            .await?;
        let mut handle = Val::None;
        let mut acquired = Val::Bool(false);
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
            handle = world
                .call(&lock_path, "open", Args::new([text("a+b")]))
                .await?;
            let mut done_2 = block(async {
                acquired = call(
                    world,
                    "hermes_cli.kanban_db_connect:_try_lock_nb",
                    Args::new([handle.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_2 = block(async {
                        acquired = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    acquired = Val::Bool(true);
                    handle = Val::None;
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
        let done_5 = block(async {
            locals.give(acquired.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_6 = block(async {
            if !handle.is_none() {
                let mut done_7 = block(async {
                    if world.is_true(&acquired).await? {
                        call(
                            world,
                            "hermes_cli.kanban_db_connect:_unlock",
                            Args::new([handle.clone()]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(
                        world,
                        &error_8,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:AttributeError")?,
                        ]),
                    )
                    .await?
                    {
                        done_7 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                let end_9 = block(async {
                    world.call(&handle, "close", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await?;
                match end_9 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_7? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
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

/// `hermes_cli.kanban_db_connect:_maybe_checkpoint_wal`
fn maybe_checkpoint_wal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_path = locals.take("db_path");
        let mut key = Val::None;
        let mut done_1 = block(async {
            key = call(
                world,
                "builtins:str",
                Args::new([world.call(&db_path, "resolve", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    key = call(world, "builtins:str", Args::new([db_path.clone()])).await?;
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
        let now = call(world, "time:monotonic", Args::default()).await?;
        let scope_3 = world
            .look_up("hermes_cli.kanban_db_connect:_WAL_CHECKPOINT_LOCK")
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let last = world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_LAST_WAL_CHECKPOINT")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !last.is_none()
                && (ordered(
                    world,
                    &op(world, Op::Sub, &now, &last).await?,
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_WAL_CHECKPOINT_INTERVAL_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let new_5 = now.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_LAST_WAL_CHECKPOINT")
                    .await?,
                &key,
                new_5,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_6 = block(async {
let row = world.call(&world.call(&conn, "execute", Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")])).await?, "fetchone", Args::default()).await?;
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "debug", Args::new([text("kanban WAL checkpoint (PASSIVE) on %s -> %s (busy, wal_frames, checkpointed_frames)"), key.clone(), if !row.is_none() { call(world, "builtins:tuple", Args::new([row.clone()])).await? } else { Val::None }])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_7.clone());
                done_6 = block(async {
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "debug",
                            Args::new([
                                text("kanban WAL checkpoint on %s skipped: %s"),
                                key.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_looks_like_tls_record_at`
fn looks_like_tls_record_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let offset = locals.take("offset");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &op(world, Op::Add, &offset, &Val::Int(5)).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                item(world, &data, &offset).await?,
                item(
                    world,
                    &data,
                    &op(world, Op::Add, &offset, &Val::Int(1)).await?,
                )
                .await?,
                item(
                    world,
                    &data,
                    &op(world, Op::Add, &offset, &Val::Int(2)).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let content_type = part_1;
        let major = part_2;
        let minor = part_3;
        let length = world
            .call(
                &world.name("builtins:int")?,
                "from_bytes",
                Args::new([
                    item(
                        world,
                        &data,
                        &slice(
                            world,
                            op(world, Op::Add, &offset, &Val::Int(3)).await?,
                            op(world, Op::Add, &offset, &Val::Int(5)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    text("big"),
                ]),
            )
            .await?;
        Ok(Val::Bool(
            (contains(
                world,
                &set(
                    world,
                    vec![Val::Int(20), Val::Int(21), Val::Int(22), Val::Int(23)],
                )
                .await?,
                &content_type,
            )
            .await?)
                && (equal(world, &major, &Val::Int(3)).await?)
                && (contains(
                    world,
                    &set(
                        world,
                        vec![
                            Val::Int(0),
                            Val::Int(1),
                            Val::Int(2),
                            Val::Int(3),
                            Val::Int(4),
                        ],
                    )
                    .await?,
                    &minor,
                )
                .await?)
                && ('compare: {
                    let side_6 = Val::Int(0);
                    let side_4 = length.clone();
                    if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    let side_5 = Val::Int(18_432);
                    if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                }),
        ))
    })
}

/// `hermes_cli.kanban_db_connect:_validate_sqlite_header`
fn validate_sqlite_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            if equal(
                world,
                &world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let read_header_bytes_preopen = world
            .look_up("hermes_cli.sqlite_safe_read:read_header_bytes_preopen")
            .await?;
        let head = world
            .call(
                &read_header_bytes_preopen,
                "__call__",
                Args::new([path.clone()]).with("length", Val::Int(64)),
            )
            .await?;
        if head.is_none()
            || world
                .is_true(
                    &world
                        .call(
                            &head,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.kanban_db_connect:_SQLITE_HEADER")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut signature = text("");
        if world
            .is_true(
                &world
                    .call(
                        &head,
                        "startswith",
                        Args::new([Val::from(vec![83, 81, 76, 105, 116])]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_connect:_looks_like_tls_record_at",
                        Args::new([head.clone(), Val::Int(5)]),
                    )
                    .await?,
                )
                .await?
        {
            signature = text(" (TLS record header detected at byte offset 5)");
        } else if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_looks_like_tls_record_at",
                    Args::new([head.clone(), Val::Int(0)]),
                )
                .await?,
            )
            .await?
        {
            signature = text(" (TLS record header detected at byte offset 0)");
        }
        return Err(raised(
            world,
            &call(
                world,
                "sqlite3:DatabaseError",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("file is not a database: invalid SQLite header for ");
                    shown_3 += &shown(world, &path, ' ', "").await?;
                    shown_3 += &shown(world, &signature, ' ', "").await?;
                    shown_3.push_str("; first_32=");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &head,
                                    &slice(world, Val::None, Val::Int(32), Val::None).await?,
                                )
                                .await?,
                                "hex",
                                Args::new([text(" ")]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_db_connect:KanbanDbCorruptError.__init__`
fn kanban_db_corrupt_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db_path = locals.take("db_path");
        let backup_path = locals.take("backup_path");
        let reason = locals.take("reason");
        world.set(&this, "db_path", db_path.clone()).await?;
        world.set(&this, "backup_path", backup_path.clone()).await?;
        world.set(&this, "reason", reason.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.kanban_db_connect:KanbanDbCorruptError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Refusing to open corrupt kanban DB at ");
                    shown_1 += &shown(world, &db_path, ' ', "").await?;
                    shown_1.push_str(": ");
                    shown_1 += &shown(world, &reason, ' ', "").await?;
                    shown_1.push_str(". Original preserved; backup at ");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_db_connect:_backup_label",
                            Args::new([backup_path.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_backup_label`
fn backup_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backup_path = locals.take("backup_path");
        Ok(if !backup_path.is_none() {
            call(world, "builtins:str", Args::new([backup_path.clone()])).await?
        } else {
            text("<backup failed>")
        })
    })
}

/// `hermes_cli.kanban_db_connect:_prune_corrupt_backups`
fn prune_corrupt_backups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent = locals.take("parent");
        let base_name = locals.take("base_name");
        let keep = locals.take("keep");
        let mut backups = Val::None;
        let mut done_1 = block(async {
            backups = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &parent,
                            "glob",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5 += &shown(world, &base_name, ' ', "").await?;
                                shown_5.push_str(".corrupt.*.bak");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let candidate = thing_4;
                    if !(world
                        .is_true(&world.call(&candidate, "is_file", Args::default()).await?)
                        .await?
                        && (!equal(world, &candidate, &keep).await?))
                    {
                        continue;
                    }
                    all_2.push(candidate.clone());
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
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
        let budget = call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_CORRUPT_BACKUP_RETENTION")
                        .await?,
                    &if !keep.is_none() {
                        Val::Int(1)
                    } else {
                        Val::Int(0)
                    },
                )
                .await?,
                Val::Int(0),
            ]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([backups.clone()])).await?,
            &budget,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mtime = world.closure(
            "hermes_cli.kanban_db_connect:_prune_corrupt_backups.<locals>._mtime",
            &[],
            prune_corrupt_backups_mtime,
            vec![Param {
                name: "item",
                kind: "",
                default: None,
            }],
            &[],
        );
        world
            .call(
                &backups,
                "sort",
                Args::default()
                    .with("key", mtime.clone())
                    .with("reverse", Val::Bool(true)),
            )
            .await?;
        let mut victim = Val::None;
        let mut each_7 = Each::of(
            world,
            &item(
                world,
                &backups,
                &slice(world, budget.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let stale = thing_8;
            let mut each_9 = Each::of(
                world,
                &Val::tuple([
                    stale.clone(),
                    world
                        .call(
                            &stale,
                            "with_name",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&stale, "name").await?,
                                &text("-wal"),
                            )
                            .await?]),
                        )
                        .await?,
                    world
                        .call(
                            &stale,
                            "with_name",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&stale, "name").await?,
                                &text("-shm"),
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                victim = thing_10;
                let scope_11 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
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
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_prune_corrupt_backups.<locals>._mtime`
fn prune_corrupt_backups_mtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &world.call(&item_, "stat", Args::default()).await?,
                        "st_mtime",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Float(0.0)));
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

/// `hermes_cli.kanban_db_connect:_backup_corrupt_db`
fn backup_corrupt_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let resolved = world.call(&path, "resolve", Args::default()).await?;
        let parent = world.get(&resolved, "parent").await?;
        let base_name = world.get(&resolved, "name").await?;
        let has_live_connection = world
            .look_up("hermes_cli.sqlite_safe_read:has_live_connection")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &has_live_connection,
                        "__call__",
                        Args::new([resolved.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "error", Args::new([text("refusing to quarantine %s: a connection to it is still open in this process, and fingerprinting the file would cancel that connection's POSIX locks. Close all connections first."), resolved.clone()])).await?;
            return Ok(Val::None);
        }
        let digest = call(world, "hashlib:sha256", Args::default()).await?;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(&resolved, "open", Args::new([text("rb")]))
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = Shared::of(entered_4);
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:iter",
                        Args::new([
                            world.closure(
                                "hermes_cli.kanban_db_connect:_backup_corrupt_db.<locals>.<lambda>",
                                &[],
                                backup_corrupt_db_lambda,
                                vec![],
                                &[("handle", &handle)],
                            ),
                            Val::from(Vec::new()),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let chunk = thing_6;
                    world
                        .call(&digest, "update", Args::new([chunk.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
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
        let candidate = op(world, Op::Div, &parent, &{
            let mut shown_8 = String::new();
            shown_8 += &shown(world, &base_name, ' ', "").await?;
            shown_8.push_str(".corrupt.");
            shown_8 += &shown(
                world,
                &item(
                    world,
                    &world.call(&digest, "hexdigest", Args::default()).await?,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(".bak");
            Val::from(shown_8)
        })
        .await?;
        if !equal(world, &world.get(&candidate, "parent").await?, &parent).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(&world.call(&candidate, "exists", Args::default()).await?)
            .await?)
        {
            let mut done_9 = block(async {
                call(
                    world,
                    "shutil:copy2",
                    Args::new([resolved.clone(), candidate.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                    done_9 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            call(
                world,
                "hermes_cli.kanban_db_connect:_prune_corrupt_backups",
                Args::new([parent.clone(), base_name.clone()]).with("keep", candidate.clone()),
            )
            .await?;
        }
        let mut each_11 = Each::of(world, &Val::tuple([text("-wal"), text("-shm")])).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let suffix = thing_12;
            let sidecar = op(
                world,
                Op::Div,
                &parent,
                &op(world, Op::Add, &base_name, &suffix).await?,
            )
            .await?;
            let sidecar_backup = op(
                world,
                Op::Div,
                &parent,
                &op(
                    world,
                    Op::Add,
                    &world.get(&candidate, "name").await?,
                    &suffix,
                )
                .await?,
            )
            .await?;
            if (!equal(world, &world.get(&sidecar, "parent").await?, &parent).await?)
                || !(world
                    .is_true(&world.call(&sidecar, "exists", Args::default()).await?)
                    .await?)
                || (!equal(world, &world.get(&sidecar_backup, "parent").await?, &parent).await?)
                || world
                    .is_true(
                        &world
                            .call(&sidecar_backup, "exists", Args::default())
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            let scope_13 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_13).await?;
            let done_14 = block(async {
                call(
                    world,
                    "shutil:copy2",
                    Args::new([sidecar.clone(), sidecar_backup.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_13, done_14).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(candidate.clone())
    })
}

/// `hermes_cli.kanban_db_connect:_backup_corrupt_db.<locals>.<lambda>`
fn backup_corrupt_db_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.shared("handle");
        Ok(world
            .call(
                &handle.get(),
                "read",
                Args::new([op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?]),
            )
            .await?)
    })
}

/// `hermes_cli.kanban_db_connect:_integrity_messages_ok`
fn integrity_messages_ok(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        Ok(Val::Bool(
            (equal(
                world,
                &call(world, "builtins:len", Args::new([messages.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &item(world, &messages, &Val::Int(0)).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("ok"),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.kanban_db_connect:_run_integrity_check`
fn run_integrity_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA integrity_check")]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(!row.is_none() && (!item(world, &row, &Val::Int(0)).await?.is_none())) {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db_connect:_probe_integrity`
fn probe_integrity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let probe = call(
            world,
            "hermes_cli.kanban_db_connect:_sqlite_connect",
            Args::new([path.clone()]),
        )
        .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db_connect:_run_integrity_check",
                    Args::new([probe.clone()]),
                )
                .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            world.call(&probe, "close", Args::default()).await?;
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

/// `hermes_cli.kanban_db_connect:_repairable_index_names`
fn repairable_index_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let names = list(vec![]);
        let mut pattern = Val::None;
        let mut match_ = Val::None;
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw = thing_2;
            let message = world
                .call(
                    &{
                        let first_3 = raw.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&message).await? {
                continue;
            }
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_REPAIRABLE_INDEX_ERROR_PATTERNS")
                    .await?,
            )
            .await?;
            let is_ended_7 = 'whole_6: {
                while let Some(thing_5) = each_4.next(world).await? {
                    pattern = thing_5;
                    match_ = world
                        .call(&pattern, "match", Args::new([message.clone()]))
                        .await?;
                    if world.is_true(&match_).await? {
                        break 'whole_6 false;
                    }
                }
                true
            };
            if is_ended_7 {
                return Ok(Val::None);
            }
            let name = world
                .call(
                    &world
                        .call(&match_, "group", Args::new([text("index")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&name).await? && (!contains(world, &names, &name).await?) {
                world
                    .call(&names, "append", Args::new([name.clone()]))
                    .await?;
            }
        }
        Ok({
            let first_8 = names.clone();
            if world.is_true(&first_8).await? {
                first_8
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.kanban_db_connect:_attempt_index_reindex_repair`
fn attempt_index_reindex_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let index_names = locals.take("index_names");
        let mut conn = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            conn = call(
                world,
                "hermes_cli.kanban_db_connect:_sqlite_connect",
                Args::new([path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        list(vec![{
                            let mut shown_3 = String::new();
                            shown_3.push_str("could not reopen for REINDEX: ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut messages = Val::None;
        let mut done_4 = block(async {
            let mut done_5 = block(async {
                let mut each_6 = Each::of(world, &index_names).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let name = thing_7;
                    let escaped = world
                        .call(&name, "replace", Args::new([text("\""), text("\"\"")]))
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("REINDEX \"");
                                shown_8 += &shown(world, &escaped, ' ', "").await?;
                                shown_8.push_str("\"");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_5 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.look_up("sqlite3:Error").await?).await? {
                    done_5 = block(async {
                        world
                            .call(&conn, "execute", Args::new([text("REINDEX")]))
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
            messages = call(
                world,
                "hermes_cli.kanban_db_connect:_run_integrity_check",
                Args::new([conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_4 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.look_up("sqlite3:Error").await?).await? {
                exc = Val::from(error_10.clone());
                done_4 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        list(vec![{
                            let mut shown_11 = String::new();
                            shown_11.push_str("REINDEX failed: ");
                            shown_11 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_11)
                        }]),
                    ])));
                })
                .await;
            }
        }
        let end_12 = block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.kanban_db_connect:_integrity_messages_ok",
                Args::new([messages.clone()]),
            )
            .await?,
            messages.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db_connect:_missing_or_empty`
fn missing_or_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(&world.call(&resolved, "exists", Args::default()).await?)
                    .await?)
                    || (equal(
                        world,
                        &world
                            .get(
                                &world.call(&resolved, "stat", Args::default()).await?,
                                "st_size",
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.kanban_db_connect:_probe_for_corruption`
fn probe_for_corruption(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let mut messages = Val::None;
        let mut done_1 = block(async {
            messages = call(
                world,
                "hermes_cli.kanban_db_connect:_probe_integrity",
                Args::new([resolved.clone()]),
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
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, {
                        let mut shown_3 = String::new();
                        shown_3.push_str("sqlite refused to open file: ");
                        shown_3 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_3)
                    }])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_integrity_messages_ok",
                    Args::new([messages.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([messages.clone(), Val::None]));
        }
        Ok(Val::tuple([messages.clone(), {
            let mut shown_4 = String::new();
            shown_4.push_str("integrity_check returned ");
            shown_4 += &shown(
                world,
                &if world.is_true(&messages).await? {
                    item(world, &messages, &Val::Int(0)).await?
                } else {
                    text("<no row>")
                },
                'r',
                "",
            )
            .await?;
            Val::from(shown_4)
        }]))
    })
}

/// `hermes_cli.kanban_db_connect:_guard_existing_db_is_healthy`
fn guard_existing_db_is_healthy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = world.call(&path, "resolve", Args::default()).await?;
            Ok(Flow::Next)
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_missing_or_empty",
                    Args::new([resolved.clone()]),
                )
                .await?,
            )
            .await?
            || (contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                    .await?,
                &call(world, "builtins:str", Args::new([resolved.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_connect:_probe_for_corruption",
                Args::new([resolved.clone()]),
            )
            .await?,
        )
        .await?;
        let messages = part_3;
        let mut reason = part_4;
        if reason.is_none() {
            return Ok(Val::None);
        }
        let backup = call(
            world,
            "hermes_cli.kanban_db_connect:_backup_corrupt_db",
            Args::new([resolved.clone()]),
        )
        .await?;
        let index_names = call(
            world,
            "hermes_cli.kanban_db_connect:_repairable_index_names",
            Args::new([{
                let first_5 = messages.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if world.is_true(&index_names).await? {
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "warning", Args::new([text("kanban DB %s failed integrity_check with index-only errors (%s); pre-repair backup at %s — attempting REINDEX auto-repair."), resolved.clone(), world.call(&text(", "), "join", Args::new([index_names.clone()])).await?, call(world, "hermes_cli.kanban_db_connect:_backup_label", Args::new([backup.clone()])).await?])).await?;
            let [part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_attempt_index_reindex_repair",
                    Args::new([resolved.clone(), index_names.clone()]),
                )
                .await?,
            )
            .await?;
            let repaired = part_6;
            let post = part_7;
            if world.is_true(&repaired).await? {
                world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "warning", Args::new([text("kanban DB %s auto-repaired via REINDEX (%s); integrity_check now clean. Pre-repair copy kept at %s."), resolved.clone(), world.call(&text(", "), "join", Args::new([index_names.clone()])).await?, call(world, "hermes_cli.kanban_db_connect:_backup_label", Args::new([backup.clone()])).await?])).await?;
                return Ok(Val::None);
            }
            reason = {
                let mut shown_8 = String::new();
                shown_8 += &shown(world, &reason, ' ', "").await?;
                shown_8.push_str(
                    "; REINDEX auto-repair attempted but integrity_check still returned ",
                );
                shown_8 += &shown(
                    world,
                    &if world.is_true(&post).await? {
                        item(world, &post, &Val::Int(0)).await?
                    } else {
                        text("<no row>")
                    },
                    'r',
                    "",
                )
                .await?;
                Val::from(shown_8)
            };
        }
        return Err(raised(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_connect:KanbanDbCorruptError",
                Args::new([resolved.clone(), backup.clone(), reason.clone()]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_db_connect:repair_db`
fn repair_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let board = locals.take("board");
        let path = if !db_path.is_none() {
            db_path.clone()
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                    "kanban_db_path",
                    Args::default().with("board", board.clone()),
                )
                .await?
        };
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = world.call(&path, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    resolved = path.clone();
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
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_missing_or_empty",
                    Args::new([resolved.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.kanban_db_connect:RepairResult",
                Args::default()
                    .with("status", text("missing"))
                    .with("db_path", resolved.clone()),
            )
            .await;
        }
        let scope_3 = call(
            world,
            "hermes_cli.kanban_db_connect:_cross_process_init_lock",
            Args::new([resolved.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_probe_for_corruption",
                    Args::new([resolved.clone()]),
                )
                .await?,
            )
            .await?;
            let messages = part_5;
            let reason = part_6;
            if messages.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:RepairResult",
                        Args::default()
                            .with("status", text("corrupt"))
                            .with("db_path", resolved.clone())
                            .with(
                                "messages",
                                list(vec![
                                    call(world, "builtins:str", Args::new([reason.clone()]))
                                        .await?,
                                ]),
                            )
                            .with(
                                "backup_path",
                                call(
                                    world,
                                    "hermes_cli.kanban_db_connect:_backup_corrupt_db",
                                    Args::new([resolved.clone()]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                ));
            }
            if reason.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:RepairResult",
                        Args::default()
                            .with("status", text("ok"))
                            .with("db_path", resolved.clone())
                            .with("messages", messages.clone()),
                    )
                    .await?,
                ));
            }
            let backup = call(
                world,
                "hermes_cli.kanban_db_connect:_backup_corrupt_db",
                Args::new([resolved.clone()]),
            )
            .await?;
            let index_names = call(
                world,
                "hermes_cli.kanban_db_connect:_repairable_index_names",
                Args::new([messages.clone()]),
            )
            .await?;
            if !world.is_true(&index_names).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:RepairResult",
                        Args::default()
                            .with("status", text("corrupt"))
                            .with("db_path", resolved.clone())
                            .with("messages", messages.clone())
                            .with("backup_path", backup.clone()),
                    )
                    .await?,
                ));
            }
            let [part_7, part_8] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_attempt_index_reindex_repair",
                    Args::new([resolved.clone(), index_names.clone()]),
                )
                .await?,
            )
            .await?;
            let repaired = part_7;
            let post = part_8;
            let scope_9 = world
                .look_up("hermes_cli.kanban_db_connect:_INIT_LOCK")
                .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                            .await?,
                        "discard",
                        Args::new([
                            call(world, "builtins:str", Args::new([resolved.clone()])).await?
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db_connect:RepairResult",
                    Args::default()
                        .with(
                            "status",
                            if world.is_true(&repaired).await? {
                                text("repaired")
                            } else {
                                text("corrupt")
                            },
                        )
                        .with("db_path", resolved.clone())
                        .with("messages", messages.clone())
                        .with("post_repair_messages", post.clone())
                        .with("backup_path", backup.clone())
                        .with("reindexed", index_names.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_schema_is_present`
fn schema_is_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut row = Val::None;
        let mut done_1 = block(async {
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='tasks' LIMIT 1")])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:DatabaseError").await?,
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
        Ok(Val::Bool(!row.is_none()))
    })
}

/// `hermes_cli.kanban_db_connect:_file_identity`
fn file_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let conn = locals.take("conn");
        let mut st = Val::None;
        let mut schema_version = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "stat", Args::default()).await?;
            let [part_2] = unpack(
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
            )
            .await?;
            schema_version = part_2;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:DatabaseError").await?,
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
        Ok(Val::tuple([
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
            schema_version.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db_connect:_is_initialized_file`
fn is_initialized_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let resolved = locals.take("resolved");
        let conn = locals.take("conn");
        let identity = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_FILES")
                    .await?,
                "get",
                Args::new([resolved.clone()]),
            )
            .await?;
        Ok({
            let first_2 = Val::Bool(!identity.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        equal(
                            world,
                            &identity,
                            &call(
                                world,
                                "hermes_cli.kanban_db_connect:_file_identity",
                                Args::new([path.clone(), conn.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.kanban_db_connect:_schema_is_present",
                            Args::new([conn.clone()]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.kanban_db_connect:_open_configured`
fn open_configured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let under_lock = locals.take("under_lock");
        let conn = call(
            world,
            "hermes_cli.kanban_db_connect:_sqlite_connect",
            Args::new([path.clone()]),
        )
        .await?;
        let mut out = Val::None;
        let mut done_1 = block(async {
            world
                .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
                .await?;
            world
                .set(
                    &conn,
                    "text_factory",
                    world
                        .get(
                            &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                            "_lossy_text",
                        )
                        .await?,
                )
                .await?;
            let scope_2 = world
                .look_up("hermes_cli.kanban_db_connect:_INIT_LOCK")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let apply_wal_with_fallback = world
                    .look_up("sqlite_support:apply_wal_with_fallback")
                    .await?;
                world
                    .call(
                        &apply_wal_with_fallback,
                        "__call__",
                        Args::new([conn.clone()]).with("db_label", {
                            let mut shown_4 = String::new();
                            shown_4.push_str("kanban.db (");
                            shown_4 +=
                                &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                            shown_4.push_str(")");
                            Val::from(shown_4)
                        }),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA synchronous=FULL")]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA wal_autocheckpoint=100")]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA journal_size_limit=8388608")]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA foreign_keys=ON")]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA secure_delete=ON")]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA cell_size_check=ON")]),
                    )
                    .await?;
                out = world
                    .call(&under_lock, "__call__", Args::new([conn.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world.call(&conn, "close", Args::default()).await?;
                    return Err(error_5.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([conn.clone(), out.clone()]))
    })
}

/// `hermes_cli.kanban_db_connect:_refuse_dead_board_resurrection`
fn refuse_dead_board_resurrection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let board = locals.take("board");
        if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        if board.is_none() {
            let tombstone = op(
                world,
                Op::Div,
                &world.get(&path, "parent").await?,
                &text("board.json"),
            )
            .await?;
            if world
                .is_true(&world.call(&tombstone, "exists", Args::default()).await?)
                .await?
            {
                let json = world.look_up("json").await?;
                let mut raw = Val::None;
                let mut done_1 = block(async {
                    raw = world
                        .call(
                            &json,
                            "loads",
                            Args::new([world
                                .call(
                                    &tombstone,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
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
                            world.name("builtins:OSError")?,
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
                if world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&raw, "get", Args::new([text("archived")]))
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
                                let mut shown_3 = String::new();
                                shown_3.push_str("kanban board ");
                                shown_3 +=
                                    &shown(world, &world.get(&path, "parent.name").await?, 'r', "")
                                        .await?;
                                shown_3.push_str(" is archived; refusing to recreate its database");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            return Ok(Val::None);
        }
        let mut slug = Val::None;
        let mut done_4 = block(async {
            slug = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                    "_normalize_board_slug",
                    Args::new([board.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                done_4 = block(async {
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
        if !world.is_true(&slug).await?
            || (equal(
                world,
                &slug,
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                        "DEFAULT_BOARD",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let meta = world
            .call(
                &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                "read_board_metadata",
                Args::new([slug.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&meta, "get", Args::new([text("archived")]))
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
                        let mut shown_6 = String::new();
                        shown_6.push_str("kanban board ");
                        shown_6 += &shown(world, &slug, 'r', "").await?;
                        shown_6.push_str(" is archived; refusing to recreate its database");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                                "board_metadata_path",
                                Args::new([slug.clone()]),
                            )
                            .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("kanban board ");
                        shown_7 += &shown(world, &slug, 'r', "").await?;
                        shown_7.push_str(
                            " does not exist; create it with `hermes kanban boards create ",
                        );
                        shown_7 += &shown(world, &slug, ' ', "").await?;
                        shown_7.push_str("`");
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:connect`
fn connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let board = locals.take("board");
        let path = Shared::of(if !db_path.is_none() {
            db_path.clone()
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                    "kanban_db_path",
                    Args::default().with("board", board.clone()),
                )
                .await?
        });
        let kanban_path_is_fenced = world
            .look_up("agent.delegation_context:kanban_path_is_fenced")
            .await?;
        let mut conn = Val::None;
        if world
            .is_true(
                &world
                    .call(&kanban_path_is_fenced, "__call__", Args::new([path.get()]))
                    .await?,
            )
            .await?
        {
            conn = call(
                world,
                "sqlite3:connect",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world.call(&path.get(), "resolve", Args::default()).await?,
                            "as_uri",
                            Args::default(),
                        )
                        .await?,
                    &text("?mode=ro"),
                )
                .await?])
                .with("uri", Val::Bool(true)),
            )
            .await?;
            world
                .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
                .await?;
            world
                .set(
                    &conn,
                    "text_factory",
                    world
                        .get(
                            &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                            "_lossy_text",
                        )
                        .await?,
                )
                .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_connect:_schema_is_present",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                world.call(&conn, "close", Args::default()).await?;
                return Err(raised(world, &call(world, "builtins:PermissionError", Args::new([text("Kanban descendants require an initialized board; ask its owner to initialize it")])).await?).await);
            }
            return Ok(conn.clone());
        }
        call(
            world,
            "hermes_cli.kanban_db_connect:_refuse_dead_board_resurrection",
            Args::new([path.get(), board.clone()]),
        )
        .await?;
        world
            .call(
                &world.get(&path.get(), "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let resolved = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([world.call(&path.get(), "resolve", Args::default()).await?]),
            )
            .await?,
        );
        if contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                .await?,
            &resolved.get(),
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_open_configured",
                    Args::new([
                        path.get(),
                        world.closure(
                            "hermes_cli.kanban_db_connect:connect.<locals>.<lambda>",
                            &[],
                            connect_lambda,
                            vec![Param {
                                name: "c",
                                kind: "",
                                default: None,
                            }],
                            &[("path", &path), ("resolved", &resolved)],
                        ),
                    ]),
                )
                .await?,
            )
            .await?;
            conn = part_1;
            let same_file = part_2;
            if world.is_true(&same_file).await? {
                return Ok(conn.clone());
            }
            world.call(&conn, "close", Args::default()).await?;
            let scope_3 = world
                .look_up("hermes_cli.kanban_db_connect:_INIT_LOCK")
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                            .await?,
                        "discard",
                        Args::new([resolved.get()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_connect:_kb").await?, "_log").await?, "warning", Args::new([text("kanban DB %s changed after this process initialized it (deleted, replaced or migrated externally); re-initializing."), path.get()])).await?;
        }
        let scope_5 = call(
            world,
            "hermes_cli.kanban_db_connect:_cross_process_init_lock",
            Args::new([path.get()]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let preflight_db_writability = world
                .look_up("sqlite_support:preflight_db_writability")
                .await?;
            world
                .call(
                    &preflight_db_writability,
                    "__call__",
                    Args::new([path.get()]).with("db_label", {
                        let mut shown_7 = String::new();
                        shown_7.push_str("kanban.db (");
                        shown_7 +=
                            &shown(world, &world.get(&path.get(), "name").await?, ' ', "").await?;
                        shown_7.push_str(")");
                        Val::from(shown_7)
                    }),
                )
                .await?;
            call(
                world,
                "hermes_cli.kanban_db_connect:_validate_sqlite_header",
                Args::new([path.get()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.kanban_db_connect:_guard_existing_db_is_healthy",
                Args::new([path.get()]),
            )
            .await?;
            resolved.set(
                call(
                    world,
                    "builtins:str",
                    Args::new([world.call(&path.get(), "resolve", Args::default()).await?]),
                )
                .await?,
            );
            let init_if_needed = world.closure(
                "hermes_cli.kanban_db_connect:connect.<locals>._init_if_needed",
                &[],
                connect_init_if_needed,
                vec![Param {
                    name: "conn",
                    kind: "",
                    default: None,
                }],
                &[("path", &path), ("resolved", &resolved)],
            );
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_open_configured",
                    Args::new([path.get(), init_if_needed.clone()]),
                )
                .await?,
            )
            .await?;
            conn = part_8;
            let _unused = part_9;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(conn.clone())
    })
}

/// `hermes_cli.kanban_db_connect:connect.<locals>.<lambda>`
fn connect_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        let path = locals.shared("path");
        let resolved = locals.shared("resolved");
        Ok(call(
            world,
            "hermes_cli.kanban_db_connect:_is_initialized_file",
            Args::new([path.get(), resolved.get(), c.clone()]),
        )
        .await?)
    })
}

/// `hermes_cli.kanban_db_connect:connect.<locals>._init_if_needed`
fn connect_init_if_needed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path = locals.shared("path");
        let resolved = locals.shared("resolved");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                .await?,
            &resolved.get(),
        )
        .await?
        {
            world
                .call(
                    &conn,
                    "executescript",
                    Args::new([world
                        .get(
                            &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                            "SCHEMA_SQL",
                        )
                        .await?]),
                )
                .await?;
            call(
                world,
                "hermes_cli.kanban_db_connect:_migrate_add_optional_columns",
                Args::new([conn.clone()]),
            )
            .await?;
            let identity = call(
                world,
                "hermes_cli.kanban_db_connect:_file_identity",
                Args::new([path.get(), conn.clone()]),
            )
            .await?;
            if !identity.is_none() {
                let new_1 = identity.clone();
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_FILES")
                        .await?,
                    &resolved.get(),
                    new_1,
                )
                .await?;
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                        .await?,
                    "add",
                    Args::new([resolved.get()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:connect_closing`
fn connect_closing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let board = locals.take("board");
        let conn = call(
            world,
            "hermes_cli.kanban_db_connect:connect",
            Args::default()
                .with("db_path", db_path.clone())
                .with("board", board.clone()),
        )
        .await?;
        let done_1 = block(async {
            locals.give(conn.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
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

/// `hermes_cli.kanban_db_connect:init_db`
fn init_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let board = locals.take("board");
        let path = if !db_path.is_none() {
            db_path.clone()
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                    "kanban_db_path",
                    Args::default().with("board", board.clone()),
                )
                .await?
        };
        call(
            world,
            "hermes_cli.kanban_db_connect:_refuse_dead_board_resurrection",
            Args::new([path.clone(), board.clone()]),
        )
        .await?;
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let scope_1 = world
            .look_up("hermes_cli.kanban_db_connect:_INIT_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_INITIALIZED_PATHS")
                        .await?,
                    "discard",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&path, "resolve", Args::default()).await?]),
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
        let scope_3 = call(
            world,
            "contextlib:closing",
            Args::new([call(
                world,
                "hermes_cli.kanban_db_connect:connect",
                Args::new([path.clone()]),
            )
            .await?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async { Ok(Flow::Next) }).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(path.clone())
    })
}

/// `hermes_cli.kanban_db_connect:_column_names`
fn column_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("PRAGMA table_info(");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str(")");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &text("name")).await?);
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.kanban_db_connect:_table_exists`
fn table_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_2 = String::new();
                                shown_2.push_str(
                                    "SELECT name FROM sqlite_master WHERE type='table' AND name='",
                                );
                                shown_2 += &shown(world, &table, ' ', "").await?;
                                shown_2.push_str("'");
                                Val::from(shown_2)
                            }]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.kanban_db_connect:_migrate_add_optional_columns`
fn migrate_add_optional_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut cols = call(
            world,
            "hermes_cli.kanban_db_connect:_column_names",
            Args::new([conn.clone(), text("tasks")]),
        )
        .await?;
        let mut name = Val::None;
        let mut ddl = Val::None;
        let mut each_1 = Each::of(
            world,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_BASE_TASK_COLUMNS")
                    .await?,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_EARLY_TASK_COLUMNS")
                    .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            name = part_3;
            ddl = part_4;
            if !contains(world, &cols, &name).await? {
                call(
                    world,
                    "hermes_cli.kanban_db_connect:_add_column_if_missing",
                    Args::new([conn.clone(), text("tasks"), name.clone(), ddl.clone()]),
                )
                .await?;
            }
        }
        cols = call(
            world,
            "hermes_cli.kanban_db_connect:_column_names",
            Args::new([conn.clone(), text("tasks")]),
        )
        .await?;
        let mut added = Val::None;
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("hermes_cli.kanban_db_connect:_RENAMED_TASK_COLUMNS")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8, part_9, part_10] = unpack(world, &thing_6).await?;
            name = part_7;
            ddl = part_8;
            let legacy = part_9;
            let copy_sql = part_10;
            if !contains(world, &cols, &name).await? {
                added = call(
                    world,
                    "hermes_cli.kanban_db_connect:_add_column_if_missing",
                    Args::new([conn.clone(), text("tasks"), name.clone(), ddl.clone()]),
                )
                .await?;
                if world.is_true(&added).await?
                    && !legacy.is_none()
                    && (contains(world, &cols, &legacy).await?)
                {
                    world
                        .call(&conn, "execute", Args::new([copy_sql.clone()]))
                        .await?;
                }
            }
        }
        let mut each_11 = Each::of(
            world,
            &world
                .look_up("hermes_cli.kanban_db_connect:_LATER_TASK_COLUMNS")
                .await?,
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            name = part_13;
            ddl = part_14;
            if !contains(world, &cols, &name).await? {
                if equal(world, &name, &text("scheduled_until")).await? {
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:_add_scheduled_until",
                        Args::new([conn.clone(), ddl.clone()]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:_add_column_if_missing",
                        Args::new([conn.clone(), text("tasks"), name.clone(), ddl.clone()]),
                    )
                    .await?;
                }
            }
        }
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_tasks_assignee_status ON tasks(assignee, status)")])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_tasks_tenant ON tasks(tenant)",
                )]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_tasks_idempotency ON tasks(idempotency_key)",
                )]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_tasks_session_id ON tasks(session_id)",
                )]),
            )
            .await?;
        if !contains(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_connect:_column_names",
                Args::new([conn.clone(), text("task_events")]),
            )
            .await?,
            &text("run_id"),
        )
        .await?
        {
            call(
                world,
                "hermes_cli.kanban_db_connect:_add_column_if_missing",
                Args::new([
                    conn.clone(),
                    text("task_events"),
                    text("run_id"),
                    text("run_id INTEGER"),
                ]),
            )
            .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_events_run ON task_events(run_id, id)",
                )]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_table_exists",
                    Args::new([conn.clone(), text("kanban_notify_subs")]),
                )
                .await?,
            )
            .await?
        {
            let notify_cols = call(
                world,
                "hermes_cli.kanban_db_connect:_column_names",
                Args::new([conn.clone(), text("kanban_notify_subs")]),
            )
            .await?;
            let mut each_15 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_NOTIFY_SUB_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_16).await?;
                name = part_17;
                ddl = part_18;
                if contains(world, &notify_cols, &name).await? {
                    continue;
                }
                call(
                    world,
                    "hermes_cli.kanban_db_connect:_add_column_if_missing",
                    Args::new([
                        conn.clone(),
                        text("kanban_notify_subs"),
                        name.clone(),
                        ddl.clone(),
                    ]),
                )
                .await?;
                if equal(world, &name, &text("delivery_mode")).await? {
                    world.call(&conn, "execute", Args::new([text("UPDATE kanban_notify_subs SET delivery_mode = 'notify+wake' WHERE platform != 'tui'")])).await?;
                }
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_connect:_table_exists",
                    Args::new([conn.clone(), text("task_runs")]),
                )
                .await?,
            )
            .await?
        {
            let run_cols = call(
                world,
                "hermes_cli.kanban_db_connect:_column_names",
                Args::new([conn.clone(), text("task_runs")]),
            )
            .await?;
            let mut each_19 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_TASK_RUN_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let [part_21, part_22] = unpack(world, &thing_20).await?;
                name = part_21;
                ddl = part_22;
                if !contains(world, &run_cols, &name).await? {
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:_add_column_if_missing",
                        Args::new([conn.clone(), text("task_runs"), name.clone(), ddl.clone()]),
                    )
                    .await?;
                }
            }
            call(
                world,
                "hermes_cli.kanban_db_connect:_backfill_legacy_inflight_runs",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        let mut each_23 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("ready"), text("promoted")]),
                Val::tuple([text("priority"), text("reprioritized")]),
                Val::tuple([text("spawn_auto_blocked"), text("gave_up")]),
            ]),
        )
        .await?;
        while let Some(thing_24) = each_23.next(world).await? {
            let [part_25, part_26] = unpack(world, &thing_24).await?;
            let old = part_25;
            let new = part_26;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE task_events SET kind = ? WHERE kind = ?"),
                        Val::tuple([new.clone(), old.clone()]),
                    ]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.kanban_db_connect:_rebuild_drifted_tables",
            Args::new([conn.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_events_non_heartbeat ON task_events(task_id, id) WHERE kind != 'heartbeat'")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_backfill_legacy_inflight_runs`
fn backfill_legacy_inflight_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db_connect:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let inflight = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, assignee, claim_lock, claim_expires, worker_pid,        max_runtime_seconds, last_heartbeat_at, started_at FROM tasks WHERE status = 'running' AND current_run_id IS NULL")])).await?, "fetchall", Args::default()).await?;
let mut each_3 = Each::of(world, &inflight).await?;
while let Some(thing_4) = each_3.next(world).await? {
let row = thing_4;
let started = { let first_5 = item(world, &row, &text("started_at")).await?;
if world.is_true(&first_5).await? { first_5 } else { call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await? } };
let cur = world.call(&conn, "execute", Args::new([text("\n                INSERT INTO task_runs (\n                    task_id, profile, status,\n                    claim_lock, claim_expires, worker_pid,\n                    max_runtime_seconds, last_heartbeat_at,\n                    started_at\n                ) VALUES (?, ?, 'running', ?, ?, ?, ?, ?, ?)\n                "), Val::tuple([item(world, &row, &text("id")).await?, item(world, &row, &text("assignee")).await?, item(world, &row, &text("claim_lock")).await?, item(world, &row, &text("claim_expires")).await?, item(world, &row, &text("worker_pid")).await?, item(world, &row, &text("max_runtime_seconds")).await?, item(world, &row, &text("last_heartbeat_at")).await?, started.clone()])])).await?;
let upd = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET current_run_id = ? WHERE id = ? AND current_run_id IS NULL"), Val::tuple([world.get(&cur, "lastrowid").await?, item(world, &row, &text("id")).await?])])).await?;
if !equal(world, &world.get(&upd, "rowcount").await?, &Val::Int(1)).await? {
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET status = 'reclaimed',     outcome = 'reclaimed', ended_at = ? WHERE id = ?"), Val::tuple([call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?, world.get(&cur, "lastrowid").await?])])).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_table_has_drifted`
fn table_has_drifted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let info = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("PRAGMA table_info(");
                            shown_1 += &shown(world, &table, ' ', "").await?;
                            shown_1.push_str(")");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        if !world.is_true(&info).await? {
            return Ok(Val::Bool(false));
        }
        if equal(world, &table, &text("kanban_notify_subs")).await? {
            let lei = {
                let mut found_2 = None;
                let mut each_4 = Each::of(world, &info).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let c = thing_5;
                    if !(equal(
                        world,
                        &item(world, &c, &text("name")).await?,
                        &text("last_event_id"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_2 = Some(c.clone());
                    break 'search_3;
                }
                match found_2 {
                    Some(found_2) => found_2,
                    None => Val::None,
                }
            };
            return Ok(Val::Bool(
                !lei.is_none()
                    && (!equal(
                        world,
                        &world
                            .call(
                                &{
                                    let first_6 = item(world, &lei, &text("type")).await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                },
                                "upper",
                                Args::default(),
                            )
                            .await?,
                        &text("INTEGER"),
                    )
                    .await?),
            ));
        }
        let id_col = {
            let mut found_7 = None;
            let mut each_9 = Each::of(world, &info).await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let c = thing_10;
                if !(equal(world, &item(world, &c, &text("name")).await?, &text("id")).await?) {
                    continue;
                }
                found_7 = Some(c.clone());
                break 'search_8;
            }
            match found_7 {
                Some(found_7) => found_7,
                None => Val::None,
            }
        };
        if id_col.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !((equal(
                world,
                &world
                    .call(
                        &{
                            let first_11 = item(world, &id_col, &text("type")).await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                text("")
                            }
                        },
                        "upper",
                        Args::default(),
                    )
                    .await?,
                &text("INTEGER"),
            )
            .await?)
                && world
                    .is_true(&item(world, &id_col, &text("pk")).await?)
                    .await?),
        ))
    })
}

/// `hermes_cli.kanban_db_connect:_add_scheduled_until`
fn add_scheduled_until(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let ddl = locals.take("ddl");
        world
            .call(
                &conn,
                "execute",
                Args::new([text("SAVEPOINT scheduled_until_add")]),
            )
            .await?;
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_connect:_add_column_if_missing",
                        Args::new([
                            conn.clone(),
                            text("tasks"),
                            text("scheduled_until"),
                            ddl.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_connect:_table_exists",
                            Args::new([conn.clone(), text("task_events")]),
                        )
                        .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db_connect:backfill_scheduled_deadlines",
                    Args::new([conn.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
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
                                Args::new([text("ROLLBACK TO scheduled_until_add")]),
                            )
                            .await?;
                        world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("RELEASE scheduled_until_add")]),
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
        world
            .call(
                &conn,
                "execute",
                Args::new([text("RELEASE scheduled_until_add")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_rebuild_drifted_tables`
fn rebuild_drifted_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let drifted = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_connect:_REBUILD_SPECS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let t = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_connect:_table_has_drifted",
                            Args::new([conn.clone(), t.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(t.clone());
            }
            all_1
        });
        if !world.is_true(&drifted).await? {
            return Ok(Val::None);
        }
        world
            .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_4 = block(async {
            let mut drop = Val::None;
            let mut extra_cols = Val::None;
            let mut extra_select = Val::None;
            let mut index_sql = Val::None;
            let mut each_5 = Each::of(world, &drifted).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let table = thing_6;
                let [part_7, part_8] = unpack(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_db_connect:_REBUILD_SPECS")
                            .await?,
                        &table,
                    )
                    .await?,
                )
                .await?;
                let create_sql = part_7;
                let index_sqls = part_8;
                let old_cols = list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(
                        world,
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([{
                                    let mut shown_12 = String::new();
                                    shown_12.push_str("PRAGMA table_info(");
                                    shown_12 += &shown(world, &table, ' ', "").await?;
                                    shown_12.push_str(")");
                                    Val::from(shown_12)
                                }]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let c = thing_11;
                        all_9.push(item(world, &c, &text("name")).await?);
                    }
                    all_9
                });
                world
                    .call(
                        &world
                            .get(
                                &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                                "_log",
                            )
                            .await?,
                        "info",
                        Args::new([
                            text("kanban migration: rebuilding %s to match current schema"),
                            table.clone(),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13.push_str("ALTER TABLE ");
                            shown_13 += &shown(world, &table, ' ', "").await?;
                            shown_13.push_str(" RENAME TO ");
                            shown_13 += &shown(world, &table, ' ', "").await?;
                            shown_13.push_str("_legacy");
                            Val::from(shown_13)
                        }]),
                    )
                    .await?;
                world
                    .call(&conn, "execute", Args::new([create_sql.clone()]))
                    .await?;
                let new_cols = call(
                    world,
                    "hermes_cli.kanban_db_connect:_column_names",
                    Args::new([conn.clone(), table.clone()]),
                )
                .await?;
                if equal(world, &table, &text("kanban_notify_subs")).await? {
                    let [part_14, part_15] = unpack(
                        world,
                        &Val::tuple([text("last_event_id"), text(", last_event_id")]),
                    )
                    .await?;
                    drop = part_14;
                    extra_cols = part_15;
                    extra_select = text(", COALESCE(CAST(last_event_id AS INTEGER), 0)");
                } else {
                    let [part_16, part_17, part_18] =
                        unpack(world, &Val::tuple([text("id"), text(""), text("")])).await?;
                    drop = part_16;
                    extra_cols = part_17;
                    extra_select = part_18;
                }
                let cols_csv = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_19 = Vec::new();
                            let mut each_20 = Each::of(world, &old_cols).await?;
                            while let Some(thing_21) = each_20.next(world).await? {
                                let c = thing_21;
                                if !((contains(world, &new_cols, &c).await?)
                                    && (!equal(world, &c, &drop).await?))
                                {
                                    continue;
                                }
                                all_19.push(c.clone());
                            }
                            all_19
                        })]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_22 = String::new();
                            shown_22.push_str("INSERT INTO ");
                            shown_22 += &shown(world, &table, ' ', "").await?;
                            shown_22.push_str(" (");
                            shown_22 += &shown(world, &cols_csv, ' ', "").await?;
                            shown_22 += &shown(world, &extra_cols, ' ', "").await?;
                            shown_22.push_str(") SELECT ");
                            shown_22 += &shown(world, &cols_csv, ' ', "").await?;
                            shown_22 += &shown(world, &extra_select, ' ', "").await?;
                            shown_22.push_str(" FROM ");
                            shown_22 += &shown(world, &table, ' ', "").await?;
                            shown_22.push_str("_legacy");
                            Val::from(shown_22)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_23 = String::new();
                            shown_23.push_str("DROP TABLE ");
                            shown_23 += &shown(world, &table, ' ', "").await?;
                            shown_23.push_str("_legacy");
                            Val::from(shown_23)
                        }]),
                    )
                    .await?;
                let mut each_24 = Each::of(world, &index_sqls).await?;
                while let Some(thing_25) = each_24.next(world).await? {
                    index_sql = thing_25;
                    world
                        .call(&conn, "execute", Args::new([index_sql.clone()]))
                        .await?;
                }
            }
            world
                .call(&conn, "execute", Args::new([text("COMMIT")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_26) = &done_4 {
            let error_26 = error_26.clone();
            if takes(world, &error_26, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    let scope_27 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.look_up("sqlite3:OperationalError").await?]),
                    )
                    .await?;
                    enter(world, &scope_27).await?;
                    let done_28 = block(async {
                        world
                            .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_27, done_28).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_26.clone());
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_check_file_length_invariant`
fn check_file_length_invariant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let file_length_matches_header = world
            .look_up("hermes_cli.sqlite_safe_read:file_length_matches_header")
            .await?;
        let mut journal_mode = Val::None;
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([text("PRAGMA journal_mode")]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            journal_mode = if world.is_true(&row).await?
                && (!item(world, &row, &Val::Int(0)).await?.is_none())
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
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
        if equal(world, &journal_mode, &text("wal")).await? {
            return Ok(Val::None);
        }
        if matches!(
            world
                .call(
                    &file_length_matches_header,
                    "__call__",
                    Args::new([conn.clone()])
                )
                .await?,
            Val::Bool(false)
        ) {
            return Err(raised(world, &call(world, "sqlite3:DatabaseError", Args::new([text("torn-extend detected: the database file is shorter than its header page count claims")])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_is_busy_error`
fn is_busy_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    (contains(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("database is locked"),
                    )
                    .await?)
                        || (contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("database is busy"),
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.kanban_db_connect:_execute_boundary_with_retry`
fn execute_boundary_with_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("hermes_cli.kanban_db_connect:_BUSY_MAX_RETRIES")
                        .await?,
                    &Val::Int(1),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attempt = thing_2;
            let mut done_3 = block(async {
                world
                    .call(&conn, "execute", Args::new([sql.clone()]))
                    .await?;
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.kanban_db_connect:_is_busy_error",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                            || (equal(
                                world,
                                &attempt,
                                &world
                                    .look_up("hermes_cli.kanban_db_connect:_BUSY_MAX_RETRIES")
                                    .await?,
                            )
                            .await?)
                        {
                            return Err(error_4.clone());
                        }
                        call(
                            world,
                            "time:sleep",
                            Args::new([call(
                                world,
                                "random:uniform",
                                Args::new([
                                    world
                                        .look_up("hermes_cli.kanban_db_connect:_BUSY_RETRY_MIN_S")
                                        .await?,
                                    world
                                        .look_up("hermes_cli.kanban_db_connect:_BUSY_RETRY_MAX_S")
                                        .await?,
                                ]),
                            )
                            .await?]),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_connect:_main_db_file`
fn main_db_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            let mut each_2 = Each::of(world, &{
                let first_7 = world
                    .call(&conn, "execute", Args::new([text("PRAGMA database_list")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                let _seq = part_4;
                let name = part_5;
                let file = part_6;
                if equal(world, &name, &text("main")).await? {
                    return Ok(Flow::Return({
                        let first_8 = file.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            Val::None
                        }
                    }));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.kanban_db_connect:write_txn`
fn write_txn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let allow_nested = locals.take("allow_nested");
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_connect:_kb").await?,
                "_assert_not_delegated_child_mutation",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_db_connect:_main_db_file",
                    Args::new([conn.clone()]),
                )
                .await?]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([conn.clone(), text("in_transaction"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            if !world.is_true(&allow_nested).await? {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("write_txn: already inside a transaction. Nested composition must opt in explicitly with write_txn(conn, allow_nested=True) (savepoint semantics; the inner RELEASE is not durable until the outer transaction commits).")])).await?).await);
            }
            let savepoint = {
                let mut shown_1 = String::new();
                shown_1.push_str("hermes_nested_");
                shown_1 += &shown(
                    world,
                    &call(world, "secrets:token_hex", Args::new([Val::Int(8)])).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("SAVEPOINT ");
                        shown_2 += &shown(world, &savepoint, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            let mut done_3 = block(async {
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        let scope_5 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.look_up("sqlite3:OperationalError").await?]),
                        )
                        .await?;
                        enter(world, &scope_5).await?;
                        let done_6 = block(async {
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_7 = String::new();
                                        shown_7.push_str("ROLLBACK TO ");
                                        shown_7 += &shown(world, &savepoint, ' ', "").await?;
                                        Val::from(shown_7)
                                    }]),
                                )
                                .await?;
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("RELEASE ");
                                        shown_8 += &shown(world, &savepoint, ' ', "").await?;
                                        Val::from(shown_8)
                                    }]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_5, done_6).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        return Err(error_4.clone());
                    })
                    .await;
                }
            } else if matches!(done_3, Ok(Flow::Next)) {
                done_3 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("RELEASE ");
                                shown_9 += &shown(world, &savepoint, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.kanban_db_connect:_execute_boundary_with_retry",
            Args::new([conn.clone(), text("BEGIN IMMEDIATE")]),
        )
        .await?;
        let mut done_10 = block(async {
            locals.give(conn.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_10 = block(async {
                    let scope_12 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.look_up("sqlite3:OperationalError").await?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        world
                            .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_12, done_13).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_11.clone());
                })
                .await;
            }
        } else if matches!(done_10, Ok(Flow::Next)) {
            done_10 = block(async {
                let mut done_14 = block(async {
                    call(
                        world,
                        "hermes_cli.kanban_db_connect:_execute_boundary_with_retry",
                        Args::new([conn.clone(), text("COMMIT")]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_15) = &done_14 {
                    let error_15 = error_15.clone();
                    if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                        done_14 = block(async {
                            let scope_16 = call(
                                world,
                                "contextlib:suppress",
                                Args::new([world.look_up("sqlite3:OperationalError").await?]),
                            )
                            .await?;
                            enter(world, &scope_16).await?;
                            let done_17 = block(async {
                                world
                                    .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            match leave(world, &scope_16, done_17).await? {
                                Flow::Next => {}
                                flow @ Flow::Return(_) => return Ok(flow),
                                flow => return Ok(flow),
                            }
                            return Err(error_15.clone());
                        })
                        .await;
                    }
                }
                match done_14? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                call(
                    world,
                    "hermes_cli.kanban_db_connect:_check_file_length_invariant",
                    Args::new([conn.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_connect:_resolve_busy_timeout_ms",
        resolve_busy_timeout_ms
    ),
    code!(
        "hermes_cli.kanban_db_connect:_sqlite_connect",
        sqlite_connect
    ),
    code!("hermes_cli.kanban_db_connect:_try_lock_nb", try_lock_nb),
    code!("hermes_cli.kanban_db_connect:_unlock", unlock),
    code!(
        "hermes_cli.kanban_db_connect:_cross_process_init_lock",
        cross_process_init_lock
    ),
    code!(
        "hermes_cli.kanban_db_connect:_dispatch_tick_lock",
        dispatch_tick_lock
    ),
    code!(
        "hermes_cli.kanban_db_connect:_maybe_checkpoint_wal",
        maybe_checkpoint_wal
    ),
    code!(
        "hermes_cli.kanban_db_connect:_looks_like_tls_record_at",
        looks_like_tls_record_at
    ),
    code!(
        "hermes_cli.kanban_db_connect:_validate_sqlite_header",
        validate_sqlite_header
    ),
    code!(
        "hermes_cli.kanban_db_connect:KanbanDbCorruptError.__init__",
        kanban_db_corrupt_error_init
    ),
    code!("hermes_cli.kanban_db_connect:_backup_label", backup_label),
    code!(
        "hermes_cli.kanban_db_connect:_prune_corrupt_backups",
        prune_corrupt_backups
    ),
    code!(
        "hermes_cli.kanban_db_connect:_backup_corrupt_db",
        backup_corrupt_db
    ),
    code!(
        "hermes_cli.kanban_db_connect:_integrity_messages_ok",
        integrity_messages_ok
    ),
    code!(
        "hermes_cli.kanban_db_connect:_run_integrity_check",
        run_integrity_check
    ),
    code!(
        "hermes_cli.kanban_db_connect:_probe_integrity",
        probe_integrity
    ),
    code!(
        "hermes_cli.kanban_db_connect:_repairable_index_names",
        repairable_index_names
    ),
    code!(
        "hermes_cli.kanban_db_connect:_attempt_index_reindex_repair",
        attempt_index_reindex_repair
    ),
    code!(
        "hermes_cli.kanban_db_connect:_missing_or_empty",
        missing_or_empty
    ),
    code!(
        "hermes_cli.kanban_db_connect:_probe_for_corruption",
        probe_for_corruption
    ),
    code!(
        "hermes_cli.kanban_db_connect:_guard_existing_db_is_healthy",
        guard_existing_db_is_healthy
    ),
    code!("hermes_cli.kanban_db_connect:repair_db", repair_db),
    code!(
        "hermes_cli.kanban_db_connect:_schema_is_present",
        schema_is_present
    ),
    code!("hermes_cli.kanban_db_connect:_file_identity", file_identity),
    code!(
        "hermes_cli.kanban_db_connect:_is_initialized_file",
        is_initialized_file
    ),
    code!(
        "hermes_cli.kanban_db_connect:_open_configured",
        open_configured
    ),
    code!(
        "hermes_cli.kanban_db_connect:_refuse_dead_board_resurrection",
        refuse_dead_board_resurrection
    ),
    code!("hermes_cli.kanban_db_connect:connect", connect),
    code!(
        "hermes_cli.kanban_db_connect:connect_closing",
        connect_closing
    ),
    code!("hermes_cli.kanban_db_connect:init_db", init_db),
    code!("hermes_cli.kanban_db_connect:_column_names", column_names),
    code!("hermes_cli.kanban_db_connect:_table_exists", table_exists),
    code!(
        "hermes_cli.kanban_db_connect:_migrate_add_optional_columns",
        migrate_add_optional_columns
    ),
    code!(
        "hermes_cli.kanban_db_connect:_backfill_legacy_inflight_runs",
        backfill_legacy_inflight_runs
    ),
    code!(
        "hermes_cli.kanban_db_connect:_table_has_drifted",
        table_has_drifted
    ),
    code!(
        "hermes_cli.kanban_db_connect:_add_scheduled_until",
        add_scheduled_until
    ),
    code!(
        "hermes_cli.kanban_db_connect:_rebuild_drifted_tables",
        rebuild_drifted_tables
    ),
    code!(
        "hermes_cli.kanban_db_connect:_check_file_length_invariant",
        check_file_length_invariant
    ),
    code!("hermes_cli.kanban_db_connect:_is_busy_error", is_busy_error),
    code!(
        "hermes_cli.kanban_db_connect:_execute_boundary_with_retry",
        execute_boundary_with_retry
    ),
    code!("hermes_cli.kanban_db_connect:_main_db_file", main_db_file),
    code!("hermes_cli.kanban_db_connect:write_txn", write_txn),
];
