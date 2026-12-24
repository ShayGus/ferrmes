//! `persistence.sqlite.admin._backup` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._backup:_close_quietly`
fn close_quietly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if !conn.is_none() {
            let scope_1 = call(
                world,
                "persistence.sqlite.admin._backup:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_uses_wal`
fn uses_wal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let mut header = Val::None;
        let scope_1 = call(world, "builtins:open", Args::new([src.clone(), text("rb")])).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let handle = entered_3;
            header = world
                .call(&handle, "read", Args::new([Val::Int(19)]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(
            (equal(
                world,
                &call(world, "builtins:len", Args::new([header.clone()])).await?,
                &Val::Int(19),
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &header, &Val::Int(18)).await?,
                    &Val::Int(2),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.admin._backup:_CopyRate.__init__`
fn copy_rate_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "seconds", Val::Float(0.0)).await?;
        world.set(&this, "pages", Val::Int(0)).await?;
        world.set(&this, "total", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_CopyRate.pages_per_second`
fn copy_rate_pages_per_second(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "pages").await?,
            &call(
                world,
                "builtins:max",
                Args::new([world.get(&this, "seconds").await?, Val::Float(1e-06)]),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.sqlite.admin._backup:_stepped_attempt`
fn stepped_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let backup_conn = locals.take("backup_conn");
        let pages = locals.take("pages");
        let check_busy = locals.shared("check_busy");
        let rate = locals.shared("rate");
        let last_remaining = Shared::of(Val::None);
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "time:monotonic", Args::default()).await?,
                Val::Bool(false),
            ]),
        )
        .await?;
        let last_tick = Shared::of(part_1);
        let last_busy = Shared::of(part_2);
        let progress = world.closure(
            "persistence.sqlite.admin._backup:_stepped_attempt.<locals>._progress",
            &[],
            stepped_attempt_progress,
            vec![
                Param {
                    name: "status",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "remaining",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "total",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("check_busy", &check_busy),
                ("last_busy", &last_busy),
                ("last_remaining", &last_remaining),
                ("last_tick", &last_tick),
                ("rate", &rate),
            ],
        );
        let mut done_3 = block(async {
            world
                .call(
                    &conn,
                    "backup",
                    Args::new([backup_conn.clone()])
                        .with("pages", pages.clone())
                        .with("progress", progress.clone())
                        .with(
                            "sleep",
                            world
                                .look_up(
                                    "persistence.sqlite.admin._backup:_ROLLBACK_BUSY_SLEEP_SECONDS",
                                )
                                .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.admin._backup:_SQLiteBackupRestarted")
                    .await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.admin._backup:_stepped_attempt.<locals>._progress`
fn stepped_attempt_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = locals.take("status");
        let remaining = locals.take("remaining");
        let total = locals.take("total");
        let check_busy = locals.shared("check_busy");
        let last_busy = locals.shared("last_busy");
        let last_remaining = locals.shared("last_remaining");
        let last_tick = locals.shared("last_tick");
        let rate = locals.shared("rate");
        world
            .call(
                &check_busy.get(),
                "__call__",
                Args::new([status.clone(), remaining.clone(), total.clone()]),
            )
            .await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        let step_seconds = call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.0),
                op(
                    world,
                    Op::Sub,
                    &op(world, Op::Sub, &now, &last_tick.get()).await?,
                    &if world.is_true(&last_busy.get()).await? {
                        world
                            .look_up(
                                "persistence.sqlite.admin._backup:_ROLLBACK_BUSY_SLEEP_SECONDS",
                            )
                            .await?
                    } else {
                        Val::Float(0.0)
                    },
                )
                .await?,
            ]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                now.clone(),
                Val::Bool(
                    contains(
                        world,
                        &Val::tuple([
                            world.look_up("sqlite3:SQLITE_BUSY").await?,
                            world.look_up("sqlite3:SQLITE_LOCKED").await?,
                        ]),
                        &status,
                    )
                    .await?,
                ),
            ]),
        )
        .await?;
        last_tick.set(part_1);
        last_busy.set(part_2);
        if !contains(
            world,
            &Val::tuple([
                world.look_up("sqlite3:SQLITE_OK").await?,
                world.look_up("sqlite3:SQLITE_DONE").await?,
            ]),
            &status,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let restarted = Val::Bool(
            !last_remaining.get().is_none()
                && (ordered(
                    world,
                    &remaining,
                    &last_remaining.get(),
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        );
        let own_3 = rate.get();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_3, "seconds").await?,
            &step_seconds,
        )
        .await?;
        world.set(&own_3, "seconds", new).await?;
        let own_4 = rate.get();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_4, "pages").await?,
            &if last_remaining.get().is_none() || world.is_true(&restarted).await? {
                op(world, Op::Sub, &total, &remaining).await?
            } else {
                op(world, Op::Sub, &last_remaining.get(), &remaining).await?
            },
        )
        .await?;
        world.set(&own_4, "pages", new).await?;
        let new_5 = total.clone();
        world.set(&rate.get(), "total", new_5).await?;
        if world.is_true(&restarted).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._backup:_SQLiteBackupRestarted",
                    Args::default(),
                )
                .await?,
            )
            .await);
        }
        last_remaining.set(remaining.clone());
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_stepped_rollback_journal_copy`
fn stepped_rollback_journal_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let backup_conn = locals.take("backup_conn");
        let check_busy = locals.take("check_busy");
        let rate = call(
            world,
            "persistence.sqlite.admin._backup:_CopyRate",
            Args::default(),
        )
        .await?;
        let mut pages = world
            .look_up("persistence.sqlite.admin._backup:_ROLLBACK_FIRST_STEP_PAGES")
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite.admin._backup:_ROLLBACK_MAX_RESTARTS")
                        .await?,
                    &Val::Int(1),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _attempt = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._backup:_stepped_attempt",
                        Args::new([
                            conn.clone(),
                            backup_conn.clone(),
                            pages.clone(),
                            check_busy.clone(),
                            rate.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            pages = call(
                world,
                "builtins:max",
                Args::new([
                    world
                        .look_up("persistence.sqlite.admin._backup:_ROLLBACK_FIRST_STEP_PAGES")
                        .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &world
                                .call(&rate, "pages_per_second", Args::default())
                                .await?,
                            &world
                                .look_up("persistence.sqlite.admin._backup:_ROLLBACK_STEP_SECONDS")
                                .await?,
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        let expected_hold = op(
            world,
            Op::Div,
            &world.get(&rate, "total").await?,
            &call(
                world,
                "builtins:max",
                Args::new([
                    world
                        .call(&rate, "pages_per_second", Args::default())
                        .await?,
                    Val::Float(1.0),
                ]),
            )
            .await?,
        )
        .await?;
        if ordered(
            world,
            &expected_hold,
            &world
                .look_up("persistence.sqlite.admin._backup:_ROLLBACK_LOCK_HOLD_SECONDS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("state.db uses a rollback journal and is written continuously; a consistent snapshot would block those writes for about ");
shown_3 += &shown(world, &expected_hold, ' ', ".1f").await?;
shown_3.push_str("s, so it was not taken. Retry when no agent turn is running.");
Val::from(shown_3) }])).await?).await);
        }
        world
            .call(
                &conn,
                "backup",
                Args::new([backup_conn.clone()])
                    .with("pages", Val::Int(-1))
                    .with("progress", check_busy.clone())
                    .with(
                        "sleep",
                        world
                            .look_up(
                                "persistence.sqlite.admin._backup:_ROLLBACK_BUSY_SLEEP_SECONDS",
                            )
                            .await?,
                    ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_wal_copy_until_deadline`
fn wal_copy_until_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let backup_conn = locals.take("backup_conn");
        let check_busy = locals.take("check_busy");
        let mut exc = Val::None;
        let mut code_ = Val::None;
        loop {
            let mut done_1 = block(async {
                world
                    .call(
                        &conn,
                        "backup",
                        Args::new([backup_conn.clone()])
                            .with("pages", Val::Int(-1))
                            .with("progress", check_busy.clone())
                            .with("sleep", Val::Float(0.1)),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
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
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        code_ = call(
                            world,
                            "builtins:getattr",
                            Args::new([exc.clone(), text("sqlite_errorcode"), Val::Int(0)]),
                        )
                        .await?;
                        if !contains(
                            world,
                            &Val::tuple([
                                world.look_up("sqlite3:SQLITE_BUSY").await?,
                                world.look_up("sqlite3:SQLITE_LOCKED").await?,
                            ]),
                            &op(world, Op::And, &code_, &Val::Int(255)).await?,
                        )
                        .await?
                        {
                            return Err(error_2.clone());
                        }
                        world
                            .call(
                                &check_busy,
                                "__call__",
                                Args::new([code_.clone(), Val::Int(0), Val::Int(0)]),
                            )
                            .await?;
                        call(world, "time:sleep", Args::new([Val::Float(0.1)])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
    })
}

/// `persistence.sqlite.admin._backup:_OffThreadCopy.__init__`
fn off_thread_copy_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let copy = locals.take("copy");
        let [part_1, part_2] = unpack(world, &Val::tuple([copy.clone(), Val::None])).await?;
        world.set(&this, "_copy", part_1).await?;
        world.set(&this, "_error", part_2).await?;
        world
            .set(
                &this,
                "thread",
                call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", world.get(&this, "_run").await?)
                        .with("name", text("sqlite-snapshot"))
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_OffThreadCopy._run`
fn off_thread_copy_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            world.call(&this, "_copy", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world.set(&this, "_error", exc.clone()).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_OffThreadCopy.run`
fn off_thread_copy_run_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&world.get(&this, "thread").await?, "start", Args::default())
            .await?;
        while world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "thread").await?,
                        "is_alive",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world.get(&this, "thread").await?,
                    "join",
                    Args::new([Val::Float(0.05)]),
                )
                .await?;
        }
        if !world.get(&this, "_error").await?.is_none() {
            return Err(raised(world, &world.get(&this, "_error").await?).await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_OffThreadCopy.running`
fn off_thread_copy_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "thread").await?,
                "is_alive",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.admin._backup:_safe_copy_db`
fn safe_copy_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let timeout_seconds = locals.shared("timeout_seconds");
        let value_1 = Val::None;
        let conn = Shared::of(value_1.clone());
        let mut backup_conn = value_1.clone();
        let mut copier = Val::None;
        let mut done_2 = block(async {
            if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                let mut open_flags = op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_WRONLY").await?,
                    &world.look_up("os:O_CREAT").await?,
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([world.look_up("os").await?, text("O_NOFOLLOW")]),
                        )
                        .await?,
                    )
                    .await?
                {
                    open_flags = change(
                        world,
                        Op::Or,
                        &open_flags,
                        &world.look_up("os:O_NOFOLLOW").await?,
                    )
                    .await?;
                }
                let secure_fd = call(
                    world,
                    "os:open",
                    Args::new([dst.clone(), open_flags.clone(), Val::Int(384)]),
                )
                .await?;
                let done_3 = block(async {
                    call(
                        world,
                        "os:fchmod",
                        Args::new([secure_fd.clone(), Val::Int(384)]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                block(async {
                    call(world, "os:close", Args::new([secure_fd.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await?;
                done_3?;
            }
            conn.set(
                call(
                    world,
                    "sqlite3:connect",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5 += &shown(
                            world,
                            &world
                                .call(
                                    &world.call(&src, "resolve", Args::default()).await?,
                                    "as_uri",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("?mode=ro");
                        Val::from(shown_5)
                    }])
                    .with("uri", Val::Bool(true))
                    .with("timeout", Val::Float(0.0))
                    .with("check_same_thread", Val::Bool(false)),
                )
                .await?,
            );
            backup_conn = call(
                world,
                "sqlite3:connect",
                Args::new([call(world, "builtins:str", Args::new([dst.clone()])).await?])
                    .with("check_same_thread", Val::Bool(false)),
            )
            .await?;
            let busy_deadline = Shared::of(
                op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([Val::Float(0.0), timeout_seconds.get()]),
                    )
                    .await?,
                )
                .await?,
            );
            let check_backup_progress = Shared::of(world.closure(
                "persistence.sqlite.admin._backup:_safe_copy_db.<locals>._check_backup_progress",
                &[],
                safe_copy_db_check_backup_progress,
                vec![
                    Param {
                        name: "status",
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
                    ("busy_deadline", &busy_deadline),
                    ("timeout_seconds", &timeout_seconds),
                ],
            ));
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._backup:_uses_wal",
                        Args::new([src.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                let wal_dst = Shared::of(backup_conn.clone());
                copier = call(
                    world,
                    "persistence.sqlite.admin._backup:_OffThreadCopy",
                    Args::new([world.closure(
                        "persistence.sqlite.admin._backup:_safe_copy_db.<locals>.<lambda>",
                        &[],
                        safe_copy_db_lambda,
                        vec![],
                        &[
                            ("_check_backup_progress", &check_backup_progress),
                            ("conn", &conn),
                            ("wal_dst", &wal_dst),
                        ],
                    )]),
                )
                .await?;
                world.call(&copier, "run", Args::default()).await?;
            } else {
                call(
                    world,
                    "persistence.sqlite.admin._backup:_stepped_rollback_journal_copy",
                    Args::new([conn.get(), backup_conn.clone(), check_backup_progress.get()]),
                )
                .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._backup:_backup_sqlite_logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("SQLite safe copy failed for %s: %s"),
                                src.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    call(
                        world,
                        "persistence.sqlite.admin._backup:_close_quietly",
                        Args::new([backup_conn.clone()]),
                    )
                    .await?;
                    backup_conn = Val::None;
                    let scope_7 = call(
                        world,
                        "persistence.sqlite.admin._backup:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        world
                            .call(
                                &dst,
                                "unlink",
                                Args::default().with("missing_ok", Val::Bool(true)),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_7, done_8).await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            if copier.is_none()
                || !(world
                    .is_true(&world.call(&copier, "running", Args::default()).await?)
                    .await?)
            {
                call(
                    world,
                    "persistence.sqlite.admin._backup:_close_quietly",
                    Args::new([backup_conn.clone()]),
                )
                .await?;
                call(
                    world,
                    "persistence.sqlite.admin._backup:_close_quietly",
                    Args::new([conn.get()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_safe_copy_db.<locals>._check_backup_progress`
fn safe_copy_db_check_backup_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = locals.take("status");
        let busy_deadline = locals.shared("busy_deadline");
        let timeout_seconds = locals.shared("timeout_seconds");
        let now = call(world, "time:monotonic", Args::default()).await?;
        if contains(
            world,
            &Val::tuple([
                world.look_up("sqlite3:SQLITE_BUSY").await?,
                world.look_up("sqlite3:SQLITE_LOCKED").await?,
            ]),
            &op(world, Op::And, &status, &Val::Int(255)).await?,
        )
        .await?
        {
            if ordered(world, &now, &busy_deadline.get(), std::cmp::Ordering::is_ge).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.admin._backup:_SQLiteBackupTimeout",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("database remained locked for ");
                            shown_1 += &shown(world, &timeout_seconds.get(), ' ', "g").await?;
                            shown_1.push_str(" seconds");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        } else {
            busy_deadline.set(
                op(
                    world,
                    Op::Add,
                    &now,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([Val::Float(0.0), timeout_seconds.get()]),
                    )
                    .await?,
                )
                .await?,
            );
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_safe_copy_db.<locals>.<lambda>`
fn safe_copy_db_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let check_backup_progress = locals.shared("_check_backup_progress");
        let conn = locals.shared("conn");
        let wal_dst = locals.shared("wal_dst");
        Ok(call(
            world,
            "persistence.sqlite.admin._backup:_wal_copy_until_deadline",
            Args::new([conn.get(), wal_dst.get(), check_backup_progress.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.admin._backup:_reclaim_abandoned_staging`
fn reclaim_abandoned_staging(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let prefix = locals.take("prefix");
        let horizon = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &world
                .look_up("persistence.sqlite.admin._backup:_ABANDONED_STAGING_SECONDS")
                .await?,
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &home,
                    "glob",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &prefix, ' ', "").await?;
                        shown_3.push_str("*.partial*");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let staged = thing_2;
            let scope_4 = call(
                world,
                "persistence.sqlite.admin._backup:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                if ordered(
                    world,
                    &world
                        .get(
                            &world.call(&staged, "stat", Args::default()).await?,
                            "st_mtime",
                        )
                        .await?,
                    &horizon,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    world.call(&staged, "unlink", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_query_ro_sqlite`
fn query_ro_sqlite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let fn_ = locals.take("fn");
        let mut conn = Val::None;
        let mut done_1 = block(async {
            conn = call(
                world,
                "persistence.sqlite.admin._backup:connect_tracked",
                Args::new([call(
                    world,
                    "persistence.sqlite.admin._backup:read_only_db_uri",
                    Args::new([path.clone()]),
                )
                .await?])
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(1.0))
                .with("tracking_path", path.clone()),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                world
                    .call(&fn_, "__call__", Args::new([conn.clone()]))
                    .await?,
                Val::None,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, exc.clone()])));
                })
                .await;
            }
        }
        block(async {
            call(
                world,
                "persistence.sqlite.admin._backup:_close_quietly",
                Args::new([conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_file_read_errors`
fn file_read_errors(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._backup:_store_error",
                            Args::new([exc.clone()]),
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_read_only_file`
fn read_only_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout_s = locals.take("timeout_s");
        let mut uri = Val::None;
        let mut done_1 = block(async {
            uri = call(
                world,
                "persistence.sqlite.admin._backup:read_only_db_uri",
                Args::new([path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "sqlite3:OperationalError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("unable to open database file: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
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
        call(
            world,
            "persistence.sqlite.admin._backup:closing",
            Args::new([call(
                world,
                "persistence.sqlite.admin._backup:connect_tracked",
                Args::new([uri.clone()])
                    .with("uri", Val::Bool(true))
                    .with("timeout", timeout_s.clone())
                    .with("tracking_path", path.clone())
                    .with("connect_fn", world.look_up("sqlite3:connect").await?),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._backup:_probe_verdict`
fn probe_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let code_ = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("sqlite_errorcode"), Val::None]),
        )
        .await?;
        Ok(
            if !code_.is_none()
                && (contains(
                    world,
                    &Val::tuple([
                        world.look_up("sqlite3:SQLITE_NOTADB").await?,
                        world.look_up("sqlite3:SQLITE_CORRUPT").await?,
                    ]),
                    &op(world, Op::And, &code_, &Val::Int(255)).await?,
                )
                .await?)
            {
                Val::Bool(false)
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.admin._backup:_wal_may_hold_pages`
fn wal_may_hold_pages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let target = call(
            world,
            "persistence.sqlite.admin._backup:Path",
            Args::new([call(world, "posixpath:realpath", Args::new([path.clone()])).await?]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .get(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &target,
                                            "with_name",
                                            Args::new([op(
                                                world,
                                                Op::Add,
                                                &world.get(&target, "name").await?,
                                                &text("-wal"),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    "stat",
                                    Args::default(),
                                )
                                .await?,
                            "st_size",
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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

/// `persistence.sqlite.admin._backup:verify_sqlite_integrity`
fn verify_sqlite_integrity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let check_header = locals.take("check_header");
        let run_pragma = locals.take("run_pragma");
        let max_bytes = locals.take("max_bytes");
        let done = world.closure(
            "persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>._done",
            &[],
            verify_sqlite_integrity_done,
            vec![
                Param {
                    name: "message",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "valid",
                    kind: "",
                    default: Some(Val::Bool(false)),
                },
                Param {
                    name: "size",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[],
        );
        let mut st = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &done,
                                "__call__",
                                Args::new([{
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("not found: ");
                                    shown_3 += &shown(world, &path, ' ', "").await?;
                                    Val::from(shown_3)
                                }]),
                            )
                            .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &done,
                                "__call__",
                                Args::new([{
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("cannot stat: ");
                                    shown_4 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_4)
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
        let size = world.get(&st, "st_size").await?;
        let wal_may_serve = {
            let first_5 = run_pragma.clone();
            if world.is_true(&first_5).await? {
                call(
                    world,
                    "persistence.sqlite.admin._backup:_wal_may_hold_pages",
                    Args::new([path.clone()]),
                )
                .await?
            } else {
                first_5
            }
        };
        let mut note = text("");
        let mut raw_verdict = text("");
        if ordered(world, &size, &Val::Int(100), std::cmp::Ordering::is_lt).await? {
            raw_verdict = {
                let mut shown_6 = String::new();
                shown_6.push_str("too small (");
                shown_6 += &shown(world, &size, ' ', "").await?;
                shown_6.push_str(" bytes) to be a valid SQLite database");
                Val::from(shown_6)
            };
            note = {
                let mut shown_7 = String::new();
                shown_7.push_str("main file only ");
                shown_7 += &shown(world, &size, ' ', "").await?;
                shown_7.push_str(" bytes, read through its WAL; ");
                Val::from(shown_7)
            };
        } else if world.is_true(&check_header).await? {
            let head = call(
                world,
                "persistence.sqlite.admin._backup:read_header_bytes_preopen",
                Args::new([path.clone()]).with(
                    "length",
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.sqlite.admin._backup:_SQLITE_HEADER")
                            .await?]),
                    )
                    .await?,
                ),
            )
            .await?;
            if head.is_none()
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([head.clone()])).await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.sqlite.admin._backup:_SQLITE_HEADER")
                            .await?]),
                    )
                    .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                note = text("cannot read header; ");
            } else if !equal(
                world,
                &head,
                &world
                    .look_up("persistence.sqlite.admin._backup:_SQLITE_HEADER")
                    .await?,
            )
            .await?
            {
                raw_verdict = {
                    let mut shown_8 = String::new();
                    shown_8.push_str("missing SQLite header magic (got ");
                    shown_8 += &shown(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &head,
                                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                                )
                                .await?,
                                "hex",
                                Args::default(),
                            )
                            .await?,
                        'r',
                        "",
                    )
                    .await?;
                    shown_8.push_str(")");
                    Val::from(shown_8)
                };
                note = {
                    let mut shown_9 = String::new();
                    shown_9.push_str("main header damaged (got ");
                    shown_9 += &shown(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &head,
                                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                                )
                                .await?,
                                "hex",
                                Args::default(),
                            )
                            .await?,
                        'r',
                        "",
                    )
                    .await?;
                    shown_9.push_str("), read through its WAL; ");
                    Val::from(shown_9)
                };
            }
        }
        let mut scanned = Val::None;
        if world.is_true(&raw_verdict).await? {
            if !world.is_true(&wal_may_serve).await? {
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([raw_verdict.clone()]).with("size", size.clone()),
                    )
                    .await;
            }
            let [part_10, part_11] = unpack(world, &call(world, "persistence.sqlite.admin._backup:_query_ro_sqlite", Args::new([path.clone(), world.closure("persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>", &[], verify_sqlite_integrity_lambda, vec![Param { name: "c", kind: "", default: None }], &[])])).await?).await?;
            let geometry = part_10;
            exc = part_11;
            if !exc.is_none() {
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([
                            {
                                let mut shown_12 = String::new();
                                shown_12 += &shown(world, &note, ' ', "").await?;
                                shown_12.push_str("page probe failed: ");
                                shown_12 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_12)
                            },
                            call(
                                world,
                                "persistence.sqlite.admin._backup:_probe_verdict",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        ])
                        .with("size", size.clone()),
                    )
                    .await;
            }
            if !(world
                .is_true(&item(world, &geometry, &Val::Int(0)).await?)
                .await?)
            {
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13 += &shown(world, &raw_verdict, ' ', "").await?;
                            shown_13.push_str("; its -wal holds no page SQLite can read");
                            Val::from(shown_13)
                        }])
                        .with("size", size.clone()),
                    )
                    .await;
            }
            scanned = call(
                world,
                "builtins:max",
                Args::new([
                    size.clone(),
                    op(
                        world,
                        Op::Mul,
                        &item(world, &geometry, &Val::Int(0)).await?,
                        &item(world, &geometry, &Val::Int(1)).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
        } else {
            scanned = size.clone();
        }
        let mut kind = Val::None;
        if (ordered(world, &max_bytes, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (ordered(world, &scanned, &max_bytes, std::cmp::Ordering::is_gt).await?)
        {
            let [part_14, part_15] = unpack(world, &call(world, "persistence.sqlite.admin._backup:_query_ro_sqlite", Args::new([path.clone(), world.closure("persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>", &[], verify_sqlite_integrity_lambda_2, vec![Param { name: "c", kind: "", default: None }], &[])])).await?).await?;
            let _unused = part_14;
            exc = part_15;
            if !exc.is_none() {
                kind = if world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?
                {
                    text("failed")
                } else {
                    text("error")
                };
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([
                            {
                                let mut shown_16 = String::new();
                                shown_16 += &shown(world, &note, ' ', "").await?;
                                shown_16.push_str("schema probe ");
                                shown_16 += &shown(world, &kind, ' ', "").await?;
                                shown_16.push_str(": ");
                                shown_16 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_16)
                            },
                            call(
                                world,
                                "persistence.sqlite.admin._backup:_probe_verdict",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        ])
                        .with("size", size.clone()),
                    )
                    .await;
            }
            return world
                .call(
                    &done,
                    "__call__",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17 += &shown(world, &note, ' ', "").await?;
                        shown_17.push_str("size ");
                        shown_17 += &shown(world, &scanned, ' ', ",").await?;
                        shown_17.push_str(" bytes exceeds max_bytes ");
                        shown_17 += &shown(world, &max_bytes, ' ', ",").await?;
                        shown_17.push_str(
                            "; skipped PRAGMA integrity_check (header + schema probe passed)",
                        );
                        Val::from(shown_17)
                    }])
                    .with("valid", Val::Bool(true))
                    .with("size", size.clone()),
                )
                .await;
        }
        if world.is_true(&run_pragma).await? {
            let [part_18, part_19] = unpack(world, &call(world, "persistence.sqlite.admin._backup:_query_ro_sqlite", Args::new([path.clone(), world.closure("persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>", &[], verify_sqlite_integrity_lambda_3, vec![Param { name: "c", kind: "", default: None }], &[])])).await?).await?;
            let rows = part_18;
            exc = part_19;
            if !exc.is_none() {
                kind = if world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?
                {
                    text("cannot open database")
                } else {
                    text("integrity check error")
                };
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([
                            {
                                let mut shown_20 = String::new();
                                shown_20 += &shown(world, &note, ' ', "").await?;
                                shown_20 += &shown(world, &kind, ' ', "").await?;
                                shown_20.push_str(": ");
                                shown_20 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_20)
                            },
                            call(
                                world,
                                "persistence.sqlite.admin._backup:_probe_verdict",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        ])
                        .with("size", size.clone()),
                    )
                    .await;
            }
            if equal(world, &rows, &list(vec![text("ok")])).await? {
                return world
                    .call(
                        &done,
                        "__call__",
                        Args::new([{
                            let mut shown_21 = String::new();
                            shown_21 += &shown(world, &note, ' ', "").await?;
                            shown_21.push_str("integrity check passed");
                            Val::from(shown_21)
                        }])
                        .with("valid", Val::Bool(true))
                        .with("size", size.clone()),
                    )
                    .await;
            }
            return world
                .call(
                    &done,
                    "__call__",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("integrity check failed: ");
                        shown_22 += &shown(
                            world,
                            &world
                                .call(
                                    &text("; "),
                                    "join",
                                    Args::new([item(
                                        world,
                                        &rows,
                                        &slice(world, Val::None, Val::Int(5), Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_22)
                    }])
                    .with("size", size.clone()),
                )
                .await;
        }
        if world.is_true(&note).await? {
            return world
                .call(
                    &done,
                    "__call__",
                    Args::new([
                        world.call(&note, "rstrip", Args::new([text("; ")])).await?,
                        Val::None,
                    ])
                    .with("size", size.clone()),
                )
                .await;
        }
        world
            .call(
                &done,
                "__call__",
                Args::new([text("header check passed")])
                    .with("valid", Val::Bool(true))
                    .with("size", size.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>._done`
fn verify_sqlite_integrity_done(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let message = locals.take("message");
        let valid = locals.take("valid");
        let size = locals.take("size");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("valid"), valid.clone());
            new_1.put(text("message"), message.clone());
            new_1.put(text("size"), size.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>`
fn verify_sqlite_integrity_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        Ok(call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &Val::tuple([text("page_count"), text("page_size")])).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let pragma = thing_3;
                    all_1.push(
                        item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &c,
                                            "execute",
                                            Args::new([{
                                                let mut shown_4 = String::new();
                                                shown_4.push_str("PRAGMA ");
                                                shown_4 += &shown(world, &pragma, ' ', "").await?;
                                                Val::from(shown_4)
                                            }]),
                                        )
                                        .await?,
                                    "fetchone",
                                    Args::default(),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?)
    })
}

/// `persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>`
fn verify_sqlite_integrity_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        Ok(Val::tuple([
            world
                .call(
                    &world
                        .call(&c, "execute", Args::new([text("PRAGMA schema_version")]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            world
                .call(
                    &world
                        .call(
                            &c,
                            "execute",
                            Args::new([text("SELECT count(*) FROM sqlite_master")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
        ]))
    })
}

/// `persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>.<lambda>`
fn verify_sqlite_integrity_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&c, "execute", Args::new([text("PRAGMA integrity_check")]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &r, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.admin._backup:_restore_epoch`
fn restore_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let connect_tracked = world
            .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._backup:closing",
            Args::new([world
                .call(
                    &connect_tracked,
                    "__call__",
                    Args::new([call(
                        world,
                        "persistence.sqlite.admin._backup:read_only_db_uri",
                        Args::new([path.clone()]),
                    )
                    .await?])
                    .with("uri", Val::Bool(true))
                    .with("tracking_path", path.clone())
                    .with("connect_fn", world.look_up("sqlite3:connect").await?),
                )
                .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text(
                                        "SELECT 1 FROM sqlite_master WHERE name='runtime_epoch'",
                                    )]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Int(0)));
            }
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT epoch FROM runtime_epoch WHERE singleton=1")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(if world.is_true(&row).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::Int(0)
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_restore_destination_epoch`
fn restore_destination_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dst = locals.take("dst");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.admin._backup:_restore_epoch",
                    Args::new([dst.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "builtins:OSError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Cannot read the canonical runtime epoch at ");
shown_3 += &shown(world, &dst, ' ', "").await?;
shown_3.push_str("; refusing in-place restore. Use `hermes sessions recover --source <snapshot> --output <separate-path>` to salvage transcripts into a separate output.");
Val::from(shown_3) }])).await?, &exc).await);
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

/// `persistence.sqlite.admin._backup:_restore_epoch_source`
fn restore_epoch_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        if (!equal(world, &world.get(&dst, "name").await?, &text("state.db")).await?)
            && (!equal(
                world,
                &world
                    .get(&world.call(&dst, "resolve", Args::default()).await?, "name")
                    .await?,
                &text("state.db"),
            )
            .await?)
        {
            locals.give(src.clone()).await?;
            return Ok(Val::None);
        }
        let floor = call(
            world,
            "persistence.sqlite.admin._backup:_restore_destination_epoch",
            Args::new([dst.clone()]),
        )
        .await?;
        if ordered(
            world,
            &floor,
            &call(
                world,
                "persistence.sqlite.admin._backup:_restore_epoch",
                Args::new([src.clone()]),
            )
            .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            locals.give(src.clone()).await?;
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "tempfile:TemporaryDirectory",
            Args::default()
                .with("prefix", text(".restore-epoch-"))
                .with("dir", world.get(&dst, "parent").await?),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let work = entered_3;
let prepared = op(world, Op::Div, &call(world, "persistence.sqlite.admin._backup:Path", Args::new([work.clone()])).await?, &text("state.db")).await?;
if !(world.is_true(&call(world, "persistence.sqlite.admin._backup:_safe_copy_db", Args::new([src.clone(), prepared.clone()])).await?).await?) {
return Err(raised(world, &call(world, "builtins:OSError", Args::new([text("Unable to stage a restore with a safe runtime epoch")])).await?).await);
}
let scope_4 = call(world, "persistence.sqlite.admin._backup:closing", Args::new([call(world, "sqlite3:connect", Args::new([prepared.clone()])).await?])).await?;
let entered_6 = enter(world, &scope_4).await?;
let done_5 = block(async {
let conn = entered_6;
world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS runtime_epoch (\n                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),\n                epoch INTEGER NOT NULL CHECK (epoch > 0), instance_id TEXT NOT NULL)")])).await?;
world.call(&conn, "execute", Args::new([text("INSERT INTO runtime_epoch VALUES(1,?, 'offline-restore')\n                ON CONFLICT(singleton) DO UPDATE SET epoch=excluded.epoch,\n                instance_id=excluded.instance_id"), Val::tuple([floor.clone()])])).await?;
world.call(&conn, "commit", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_4, done_5).await?;
world.call(&prepared, "chmod", Args::new([world.get(&world.call(&src, "stat", Args::default()).await?, "st_mode").await?])).await?;
locals.give(prepared.clone()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_restore_db_pages`
fn restore_db_pages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let before_publish = locals.take("before_publish");
        let connect_tracked = world
            .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
            .await?;
        let mut dst_conn = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
dst_conn = world.call(&connect_tracked, "__call__", Args::new([call(world, "builtins:str", Args::new([dst.clone()])).await?]).with("tracking_path", dst.clone())).await?;
if before_publish.is_none() {
let mut done_2 = block(async {
world.call(&dst_conn, "execute", Args::new([text("PRAGMA wal_checkpoint(TRUNCATE)")])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.look_up("sqlite3:Error").await?).await? {
exc = Val::from(error_3.clone());
done_2 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "debug", Args::new([text("Pre-restore WAL checkpoint of %s skipped: %s"), dst.clone(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
done_2?;
}
let src_conn = call(world, "sqlite3:connect", Args::new([call(world, "persistence.sqlite.admin._backup:read_only_db_uri", Args::new([src.clone()])).await?]).with("uri", Val::Bool(true))).await?;
let done_4 = block(async {
if before_publish.is_none() {
world.call(&src_conn, "backup", Args::new([dst_conn.clone()])).await?;
}
else {
call(world, "persistence.sqlite.admin._backup:_backup_with_writers_held_off", Args::new([src_conn.clone(), dst_conn.clone(), before_publish.clone()])).await?;
}
Ok(Flow::Next)
}).await;
block(async {
world.call(&src_conn, "close", Args::default()).await?;
Ok(Flow::Next)
}).await?;
done_4?;
world.call(&dst_conn, "close", Args::default()).await?;
let mut done_6 = block(async {
let mode = world.get(&world.call(&src, "stat", Args::default()).await?, "st_mode").await?;
world.call(&dst, "chmod", Args::new([mode.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
exc = Val::from(error_7.clone());
done_6 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "warning", Args::new([text("Restored %s but could not apply the snapshot's file mode: %s"), dst.clone(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
done_6?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &world
                    .look_up("persistence.sqlite.admin._backup:_PrePublishFailed")
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_8.clone());
                done_1 = block(async {
                    call(
                        world,
                        "persistence.sqlite.admin._backup:_close_quietly",
                        Args::new([dst_conn.clone()]),
                    )
                    .await?;
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._backup:logger")
                                .await?,
                            "error",
                            Args::new([
                                text("Restore of %s stopped before publication: %s"),
                                dst.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_8.clone());
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "warning", Args::new([text("SQLite safe restore failed for %s -> %s: %s"), src.clone(), dst.clone(), exc.clone()])).await?;
if !dst_conn.is_none() {
let mut done_9 = block(async {
world.call(&dst_conn, "close", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_10) = &done_9 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("sqlite3:Error").await?).await? {
let close_exc = Val::from(error_10.clone());
done_9 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "debug", Args::new([text("Closing %s before the fallback restore failed: %s"), dst.clone(), close_exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
done_9?;
}
return Ok(Flow::Return(call(world, "persistence.sqlite.admin._backup:_replace_db_file", Args::new([src.clone(), dst.clone(), before_publish.clone()])).await?));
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

/// `persistence.sqlite.admin._backup:_backup_with_writers_held_off`
fn backup_with_writers_held_off(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src_conn = locals.take("src_conn");
        let dst_conn = locals.take("dst_conn");
        let before_publish = locals.shared("before_publish");
        if ordered(
            world,
            &item(
                world,
                &world
                    .call(
                        &world
                            .call(&src_conn, "execute", Args::new([text("PRAGMA page_count")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._backup:_PrePublishFailed",
                    Args::new([text("the snapshot holds no table; refusing to publish it")]),
                )
                .await?,
            )
            .await);
        }
        let ran = Shared::of(Val::Bool(false));
        let progress = world.closure(
            "persistence.sqlite.admin._backup:_backup_with_writers_held_off.<locals>._progress",
            &[],
            backup_with_writers_held_off_progress,
            vec![
                Param {
                    name: "status",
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
            &[("before_publish", &before_publish), ("ran", &ran)],
        );
        world
            .call(
                &src_conn,
                "backup",
                Args::new([dst_conn.clone()])
                    .with("pages", Val::Int(1))
                    .with("progress", progress.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_backup_with_writers_held_off.<locals>._progress`
fn backup_with_writers_held_off_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = locals.take("status");
        let before_publish = locals.shared("before_publish");
        let ran = locals.shared("ran");
        if world.is_true(&ran.get()).await?
            || (!equal(world, &status, &world.look_up("sqlite3:SQLITE_OK").await?).await?)
        {
            return Ok(Val::None);
        }
        ran.set(Val::Bool(true));
        let mut done_1 = block(async {
            world
                .call(&before_publish.get(), "__call__", Args::default())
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
                            "persistence.sqlite.admin._backup:_PrePublishFailed",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:_replace_db_file`
fn replace_db_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let before_publish = locals.take("before_publish");
        let liveconnectionerror = world
            .look_up("hermes_cli.sqlite_safe_read:LiveConnectionError")
            .await?;
        let offline_file_access = world
            .look_up("hermes_cli.sqlite_safe_read:offline_file_access")
            .await?;
        let target = call(
            world,
            "persistence.sqlite.admin._backup:Path",
            Args::new([call(world, "posixpath:realpath", Args::new([dst.clone()])).await?]),
        )
        .await?;
        let tmp = op(world, Op::Div, &world.get(&target, "parent").await?, &{
            let mut shown_1 = String::new();
            shown_1.push_str(".");
            shown_1 += &shown(world, &world.get(&target, "name").await?, ' ', "").await?;
            shown_1.push_str(".snap_restore");
            Val::from(shown_1)
        })
        .await?;
        let mut done_2 = block(async {
let holders = call(world, "persistence.sqlite.admin._backup:foreign_state_db_holders", Args::new([target.clone()])).await?;
if world.is_true(&holders).await? {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "error", Args::new([text("Refusing unlink+move restore of %s: other processes hold the database or its WAL open, or the holder scan could not rule them out (%s). Stop them and retry."), dst.clone(), holders.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let scope_3 = world.call(&offline_file_access, "__call__", Args::new([target.clone()]).with("what", text("unlink+move restore of"))).await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
world.call(&tmp, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
if !(world.is_true(&call(world, "persistence.sqlite.admin._backup:_safe_copy_db", Args::new([src.clone(), tmp.clone()])).await?).await?) {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "error", Args::new([text("Refusing unlink+move restore of %s: no consistent copy of %s"), dst.clone(), src.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let staged = call(world, "persistence.sqlite.admin._backup:verify_sqlite_integrity", Args::new([tmp.clone()])).await?;
if !matches!(item(world, &staged, &text("valid")).await?, Val::Bool(true)) {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "error", Args::new([text("Refusing unlink+move restore of %s: the staged copy did not verify (%s)"), dst.clone(), item(world, &staged, &text("message")).await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&tmp, "chmod", Args::new([world.get(&world.call(&src, "stat", Args::default()).await?, "st_mode").await?])).await?;
if !before_publish.is_none() {
let mut done_5 = block(async {
world.call(&before_publish, "__call__", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_5 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
let exc = Val::from(error_6.clone());
done_5 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "error", Args::new([text("Restore of %s stopped before publication: %s"), dst.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_5? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
}
world.call(&target, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
let mut each_7 = Each::of(world, &Val::tuple([text("-wal"), text("-shm"), text("-journal")])).await?;
while let Some(thing_8) = each_7.next(world).await? {
let sidecar_suffix = thing_8;
world.call(&world.call(&target, "with_name", Args::new([op(world, Op::Add, &world.get(&target, "name").await?, &sidecar_suffix).await?])).await?, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
}
call(world, "shutil:move", Args::new([call(world, "builtins:str", Args::new([tmp.clone()])).await?, call(world, "builtins:str", Args::new([target.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_9) = &done_2 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &liveconnectionerror).await? {
                let exc2 = Val::from(error_9.clone());
                done_2 = block(async {
world.call(&world.look_up("persistence.sqlite.admin._backup:logger").await?, "error", Args::new([text("Refusing unlink+move restore of %s: %s Close the in-process database handles (or restart Hermes) and retry."), dst.clone(), exc2.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            } else if takes(
                world,
                &error_9,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc2 = Val::from(error_9.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._backup:logger")
                                .await?,
                            "error",
                            Args::new([
                                text("Fallback restore also failed for %s -> %s: %s"),
                                src.clone(),
                                dst.clone(),
                                exc2.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            let scope_11 = call(
                world,
                "persistence.sqlite.admin._backup:suppress",
                Args::new([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?;
            enter(world, &scope_11).await?;
            let done_12 = block(async {
                world
                    .call(
                        &tmp,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_11, done_12).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.backup_to`
fn backup_admin_backup_to(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let dst = locals.take("dst");
        let timeout_seconds = locals.take("timeout_seconds");
        call(
            world,
            "persistence.sqlite.admin._backup:_safe_copy_db",
            Args::new([world.get(&this, "db_path").await?, dst.clone()])
                .with("timeout_seconds", timeout_seconds.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.preflight_backup`
fn backup_admin_preflight_backup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = world.get(&this, "db_path").await?;
        let home = world.get(&source, "parent").await?;
        if !(world
            .is_true(&world.call(&source, "exists", Args::default()).await?)
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("path"), Val::None);
                new_1.put(text("message"), text("state.db not found (fresh install?)"));
                new_1.done()
            });
        }
        let prefix = text("state.db.pre-update-emergency-");
        call(
            world,
            "persistence.sqlite.admin._backup:_reclaim_abandoned_staging",
            Args::new([home.clone(), prefix.clone()]),
        )
        .await?;
        let stamp = world
            .call(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._backup:datetime")
                            .await?,
                        "now",
                        Args::new([world
                            .look_up("persistence.sqlite.admin._backup:UTC")
                            .await?]),
                    )
                    .await?,
                "strftime",
                Args::new([text("%Y-%m-%dT%H-%M-%S-%fZ")]),
            )
            .await?;
        let destination = op(world, Op::Div, &home, &{
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &prefix, ' ', "").await?;
            shown_2 += &shown(world, &stamp, ' ', "").await?;
            shown_2.push_str("-");
            shown_2 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(".bak");
            Val::from(shown_2)
        })
        .await?;
        let staged = op(world, Op::Div, &home, &{
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &prefix, ' ', "").await?;
            shown_3 += &shown(world, &stamp, ' ', "").await?;
            shown_3.push_str("-");
            shown_3 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(".partial");
            Val::from(shown_3)
        })
        .await?;
        let mut size = Val::None;
        let done_4 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.admin._backup:_safe_copy_db", Args::new([source.clone(), staged.clone()])).await?).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("SQLite safe copy failed; previous emergency snapshots were retained")])).await?).await);
}
size = world.get(&world.call(&staged, "stat", Args::default()).await?, "st_size").await?;
if ordered(world, &size, &world.look_up("persistence.sqlite.admin._backup:DEFAULT_INTEGRITY_CHECK_MAX_BYTES").await?, std::cmp::Ordering::is_gt).await? {
let verdict = call(world, "persistence.sqlite.admin._backup:verify_sqlite_integrity", Args::new([staged.clone()]).with("run_pragma", Val::Bool(false)).with("max_bytes", world.look_up("persistence.sqlite.admin._backup:DEFAULT_INTEGRITY_CHECK_MAX_BYTES").await?)).await?;
if !matches!(item(world, &verdict, &text("valid")).await?, Val::Bool(true)) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SQLite snapshot integrity check failed: ");
shown_5 += &shown(world, &item(world, &verdict, &text("message")).await?, ' ', "").await?;
Val::from(shown_5) }])).await?).await);
}
}
else {
let connection = call(world, "sqlite3:connect", Args::new([call(world, "builtins:str", Args::new([staged.clone()])).await?])).await?;
let done_6 = block(async {
let result = world.call(&world.call(&connection, "execute", Args::new([text("PRAGMA quick_check")])).await?, "fetchall", Args::default()).await?;
if !equal(world, &result, &list(vec![Val::tuple([text("ok")])])).await? {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SQLite snapshot integrity check failed: ");
shown_7 += &shown(world, &result, ' ', "").await?;
Val::from(shown_7) }])).await?).await);
}
Ok(Flow::Next)
}).await;
block(async {
world.call(&connection, "close", Args::default()).await?;
Ok(Flow::Next)
}).await?;
done_6?;
}
call(world, "os:replace", Args::new([staged.clone(), destination.clone()])).await?;
Ok(Flow::Next)
}).await;
        block(async {
            world
                .call(
                    &staged,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            let mut each_10 = Each::of(
                world,
                &Val::tuple([text("-journal"), text("-wal"), text("-shm")]),
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let sidecar = thing_11;
                world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.admin._backup:Path",
                            Args::new([{
                                let mut shown_12 = String::new();
                                shown_12 += &shown(world, &staged, ' ', "").await?;
                                shown_12 += &shown(world, &sidecar, ' ', "").await?;
                                Val::from(shown_12)
                            }]),
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        let mut exc = Val::None;
        let mut each_13 = Each::of(
            world,
            &item(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &home,
                            "glob",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15 += &shown(world, &prefix, ' ', "").await?;
                                shown_15.push_str("*.bak");
                                Val::from(shown_15)
                            }]),
                        )
                        .await?])
                    .with("reverse", Val::Bool(true)),
                )
                .await?,
                &slice(world, Val::Int(2), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let old = thing_14;
            let mut done_16 = block(async {
                world.call(&old, "unlink", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_16 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_17.clone());
                    done_16 = block(async {
                        world
                            .call(
                                &world
                                    .look_up(
                                        "persistence.sqlite.admin._backup:_backup_sqlite_logger",
                                    )
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Could not prune emergency snapshot %s: %s"),
                                    old.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_16?;
        }
        Ok({
            let new_18 = NewDict::default();
            new_18.put(
                text("path"),
                call(world, "builtins:str", Args::new([destination.clone()])).await?,
            );
            new_18.put(text("bytes"), size.clone());
            new_18.done()
        })
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.verify_file`
fn backup_admin_verify_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let max_bytes = locals.take("max_bytes");
        call(
            world,
            "persistence.sqlite.admin._backup:verify_sqlite_integrity",
            Args::new([path.clone()]).with("max_bytes", max_bytes.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.restore_from`
fn backup_admin_restore_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let snapshot = locals.take("snapshot");
        let before_publish = locals.take("before_publish");
        world
            .call(
                &this,
                "_require_writable",
                Args::new([text("restore_from")]),
            )
            .await?;
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let exclusive_maintenance = world
            .look_up("gateway.runtime_ownership:exclusive_maintenance")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([snapshot.clone(), world.get(&this, "db_path").await?]),
        )
        .await?;
        let src = part_1;
        let dst = part_2;
        let source_check = call(
            world,
            "persistence.sqlite.admin._backup:verify_sqlite_integrity",
            Args::new([src.clone()]),
        )
        .await?;
        if !(world
            .is_true(&item(world, &source_check, &text("valid")).await?)
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._backup:logger")
                        .await?,
                    "error",
                    Args::new([
                        text("Refusing SQLite restore from %s: %s"),
                        src.clone(),
                        item(world, &source_check, &text("message")).await?,
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let mut done_3 = block(async {
            let scope_4 = world
                .call(
                    &exclusive_maintenance,
                    "__call__",
                    Args::new([list(vec![
                        world
                            .get(
                                &world.call(&dst, "absolute", Args::default()).await?,
                                "parent",
                            )
                            .await?,
                        world
                            .get(
                                &world.call(&dst, "resolve", Args::default()).await?,
                                "parent",
                            )
                            .await?,
                    ])]),
                )
                .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let scope_6 = call(
                    world,
                    "persistence.sqlite.admin._backup:_restore_epoch_source",
                    Args::new([src.clone(), dst.clone()]),
                )
                .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    let prepared = entered_8;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite.admin._backup:_restore_db_pages",
                            Args::new([prepared.clone(), dst.clone(), before_publish.clone()]),
                        )
                        .await?,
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
            match leave(world, &scope_4, done_5).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    ownershipconflict.clone(),
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_9.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._backup:logger")
                                .await?,
                            "error",
                            Args::new([text("%s"), exc.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite.admin._backup:BackupAdmin.restore_epoch_floor`
fn backup_admin_restore_epoch_floor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._backup:_restore_destination_epoch",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.session_row_counts`
fn backup_admin_session_row_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = world.get(&this, "db_path").await?;
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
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
                        "persistence.sqlite.admin._backup:read_only_db_uri",
                        Args::new([path.clone()]),
                    )
                    .await?])
                    .with("uri", Val::Bool(true))
                    .with("tracking_path", path.clone())
                    .with("connect_fn", world.look_up("sqlite3:connect").await?),
                )
                .await?;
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let sessions = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT COUNT(*) FROM sessions")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            let messages = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT COUNT(*) FROM messages")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                call(world, "builtins:int", Args::new([sessions.clone()])).await?,
                call(world, "builtins:int", Args::new([messages.clone()])).await?,
            ])));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.has_runtime_ledger_rows`
fn backup_admin_has_runtime_ledger_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let db_path = path.clone();
        if !(world
            .is_true(&world.call(&db_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
let connect_tracked = world.look_up("hermes_cli.sqlite_safe_read:connect_tracked").await?;
let scope_2 = call(world, "persistence.sqlite.admin._backup:closing", Args::new([world.call(&connect_tracked, "__call__", Args::new([call(world, "persistence.sqlite.admin._backup:read_only_db_uri", Args::new([db_path.clone()])).await?]).with("uri", Val::Bool(true)).with("timeout", Val::Float(5.0)).with("tracking_path", db_path.clone()).with("connect_fn", world.look_up("sqlite3:connect").await?)).await?])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let conn = entered_4;
return Ok(Flow::Return(call(world, "builtins:bool", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.admin._backup:_LEDGER_PROBE").await?])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?));
}).await;
match leave(world, &scope_2, done_3).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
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

/// `persistence.sqlite.admin._backup:BackupAdmin.has_runtime_ledger_table`
fn backup_admin_has_runtime_ledger_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._backup:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = call(world, "persistence.sqlite.admin._backup:closing", Args::new([call(world, "sqlite3:connect", Args::new([call(world, "persistence.sqlite.admin._backup:read_only_db_uri", Args::new([path.clone()])).await?]).with("uri", Val::Bool(true))).await?])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE name='session_admissions'")])).await?, "fetchone", Args::default()).await?.is_none())));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.schema_version_of`
fn backup_admin_schema_version_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout_s = locals.take("timeout_s");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._backup:_file_read_errors",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.admin._backup:_read_only_file",
                Args::new([path.clone(), timeout_s.clone()]),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT version FROM schema_version LIMIT 1")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(
            if world.is_true(&row).await?
                && world
                    .is_instance(
                        &item(world, &row, &Val::Int(0)).await?,
                        &world.name("builtins:int")?,
                    )
                    .await?
            {
                item(world, &row, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.table_names_of`
fn backup_admin_table_names_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout_s = locals.take("timeout_s");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._backup:_file_read_errors",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.admin._backup:_read_only_file",
                Args::new([path.clone(), timeout_s.clone()]),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:frozenset",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(
                                world,
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([text(
                                            "SELECT name FROM sqlite_master WHERE type='table'",
                                        )]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let row = thing_8;
                                all_6.push(item(world, &row, &Val::Int(0)).await?);
                            }
                            all_6
                        })]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._backup:BackupAdmin.recover_transcripts`
fn backup_admin_recover_transcripts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let output = locals.take("output");
        let inspect_only = locals.take("inspect_only");
        let work_dir = locals.take("work_dir");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let allow_partial = locals.take("allow_partial");
        if world.is_true(&inspect_only).await? {
            return world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._backup:_recovery")
                        .await?,
                    "inspect_session_database",
                    Args::new([source.clone()]).with("work_dir", work_dir.clone()),
                )
                .await;
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._backup:_recovery")
                    .await?,
                "recover_session_database",
                Args::new([source.clone(), output.clone()])
                    .with("work_dir", work_dir.clone())
                    .with("chunk_size", chunk_size.clone())
                    .with("progress_cb", progress_cb.clone())
                    .with("allow_partial", allow_partial.clone()),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._backup:_close_quietly",
        close_quietly
    ),
    code!("persistence.sqlite.admin._backup:_uses_wal", uses_wal),
    code!(
        "persistence.sqlite.admin._backup:_CopyRate.__init__",
        copy_rate_init
    ),
    code!(
        "persistence.sqlite.admin._backup:_CopyRate.pages_per_second",
        copy_rate_pages_per_second
    ),
    code!(
        "persistence.sqlite.admin._backup:_stepped_attempt",
        stepped_attempt
    ),
    code!(
        "persistence.sqlite.admin._backup:_stepped_attempt.<locals>._progress",
        stepped_attempt_progress
    ),
    code!(
        "persistence.sqlite.admin._backup:_stepped_rollback_journal_copy",
        stepped_rollback_journal_copy
    ),
    code!(
        "persistence.sqlite.admin._backup:_wal_copy_until_deadline",
        wal_copy_until_deadline
    ),
    code!(
        "persistence.sqlite.admin._backup:_OffThreadCopy.__init__",
        off_thread_copy_init
    ),
    code!(
        "persistence.sqlite.admin._backup:_OffThreadCopy._run",
        off_thread_copy_run
    ),
    code!(
        "persistence.sqlite.admin._backup:_OffThreadCopy.run",
        off_thread_copy_run_2
    ),
    code!(
        "persistence.sqlite.admin._backup:_OffThreadCopy.running",
        off_thread_copy_running
    ),
    code!(
        "persistence.sqlite.admin._backup:_safe_copy_db",
        safe_copy_db
    ),
    code!(
        "persistence.sqlite.admin._backup:_safe_copy_db.<locals>._check_backup_progress",
        safe_copy_db_check_backup_progress
    ),
    code!(
        "persistence.sqlite.admin._backup:_safe_copy_db.<locals>.<lambda>",
        safe_copy_db_lambda
    ),
    code!(
        "persistence.sqlite.admin._backup:_reclaim_abandoned_staging",
        reclaim_abandoned_staging
    ),
    code!(
        "persistence.sqlite.admin._backup:_query_ro_sqlite",
        query_ro_sqlite
    ),
    code!(
        "persistence.sqlite.admin._backup:_file_read_errors",
        file_read_errors
    ),
    code!(
        "persistence.sqlite.admin._backup:_read_only_file",
        read_only_file
    ),
    code!(
        "persistence.sqlite.admin._backup:_probe_verdict",
        probe_verdict
    ),
    code!(
        "persistence.sqlite.admin._backup:_wal_may_hold_pages",
        wal_may_hold_pages
    ),
    code!(
        "persistence.sqlite.admin._backup:verify_sqlite_integrity",
        verify_sqlite_integrity
    ),
    code!(
        "persistence.sqlite.admin._backup:verify_sqlite_integrity.<locals>._done",
        verify_sqlite_integrity_done
    ),
    code!(
        "persistence.sqlite.admin._backup:_restore_epoch",
        restore_epoch
    ),
    code!(
        "persistence.sqlite.admin._backup:_restore_destination_epoch",
        restore_destination_epoch
    ),
    code!(
        "persistence.sqlite.admin._backup:_restore_epoch_source",
        restore_epoch_source
    ),
    code!(
        "persistence.sqlite.admin._backup:_restore_db_pages",
        restore_db_pages
    ),
    code!(
        "persistence.sqlite.admin._backup:_backup_with_writers_held_off",
        backup_with_writers_held_off
    ),
    code!(
        "persistence.sqlite.admin._backup:_backup_with_writers_held_off.<locals>._progress",
        backup_with_writers_held_off_progress
    ),
    code!(
        "persistence.sqlite.admin._backup:_replace_db_file",
        replace_db_file
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.backup_to",
        backup_admin_backup_to
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.preflight_backup",
        backup_admin_preflight_backup
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.verify_file",
        backup_admin_verify_file
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.restore_from",
        backup_admin_restore_from
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.restore_epoch_floor",
        backup_admin_restore_epoch_floor
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.session_row_counts",
        backup_admin_session_row_counts
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.has_runtime_ledger_rows",
        backup_admin_has_runtime_ledger_rows
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.has_runtime_ledger_table",
        backup_admin_has_runtime_ledger_table
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.schema_version_of",
        backup_admin_schema_version_of
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.table_names_of",
        backup_admin_table_names_of
    ),
    code!(
        "persistence.sqlite.admin._backup:BackupAdmin.recover_transcripts",
        backup_admin_recover_transcripts
    ),
];
