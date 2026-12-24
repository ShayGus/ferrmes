//! `persistence.sqlite.admin._doctor` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._doctor:_header_mode`
fn header_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut head = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([db_path.clone(), text("rb")]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let fh = entered_3;
            head = world.call(&fh, "read", Args::new([Val::Int(20)])).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(20),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &head,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?,
                &Val::from(vec![
                    83, 81, 76, 105, 116, 101, 32, 102, 111, 114, 109, 97, 116, 32, 51, 0,
                ]),
            )
            .await?)
        {
            return Ok(text("not-a-database"));
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._doctor:_MODE_BY_HEADER_VERSION")
                    .await?,
                "get",
                Args::new([
                    Val::tuple([
                        item(world, &head, &Val::Int(18)).await?,
                        item(world, &head, &Val::Int(19)).await?,
                    ]),
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("unknown(");
                        shown_4 +=
                            &shown(world, &item(world, &head, &Val::Int(18)).await?, ' ', "")
                                .await?;
                        shown_4.push_str("/");
                        shown_4 +=
                            &shown(world, &item(world, &head, &Val::Int(19)).await?, ' ', "")
                                .await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    },
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.admin._doctor:_refusal`
fn refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let current = locals.take("current");
        let on_cross_vm_fs = locals.take("on_cross_vm_fs");
        if (equal(world, &current, &text("not-a-database")).await?)
            || world
                .is_true(
                    &world
                        .call(&current, "startswith", Args::new([text("unknown(")]))
                        .await?,
                )
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("its file header reads ");
                shown_1 += &shown(world, &current, ' ', "").await?;
                shown_1.push_str(", so it is not a Hermes SQLite store this command can convert (pass --db PATH to point at one).");
                Val::from(shown_1)
            });
        }
        if (equal(world, &target, &text("wal")).await?) && world.is_true(&on_cross_vm_fs).await? {
            return Ok(text(
                "WAL shared memory silently corrupts on cross-VM filesystems (virtiofs/9p — Docker Desktop, OrbStack, Lima bind mounts). Keep this store on journal_mode=delete or move it to a native filesystem.",
            ));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._doctor:_watcher_mtime_ns`
fn watcher_mtime_ns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mtime_ns",
                    )
                    .await?,
            ));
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

/// `persistence.sqlite.admin._doctor:_newest_mtime_ns`
fn newest_mtime_ns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world
                                .look_up("persistence.sqlite.admin._doctor:_watcher_mtime_ns")
                                .await?,
                            paths.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let m = thing_3;
                    if !!m.is_none() {
                        continue;
                    }
                    all_1.push(m.clone());
                }
                all_1
            })])
            .with("default", Val::None),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:SQLiteRepairGuard.__init__`
fn sqlite_repair_guard_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        world.set(&this, "_conn", conn.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._doctor:SQLiteRepairGuard.wal_checkpoint_passive`
fn sqlite_repair_guard_wal_checkpoint_passive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._doctor:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_conn").await?,
                    "execute",
                    Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.stats`
fn doctor_admin_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:collect_state_db_stats",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.holder_count`
fn doctor_admin_holder_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:count_db_holders",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.deleted_sidecar_holders`
fn doctor_admin_deleted_sidecar_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:iter_deleted_sqlite_sidecar_holders",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.foreign_holders`
fn doctor_admin_foreign_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:foreign_state_db_holders",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.held_refusal`
fn doctor_admin_held_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let command = locals.take("command");
        let force_hint = locals.take("force_hint");
        call(
            world,
            "persistence.sqlite.admin._doctor:held_store_refusal",
            Args::new([world.get(&this, "db_path").await?])
                .with("command", command.clone())
                .with("force_hint", force_hint.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.live_writer_holds`
fn doctor_admin_live_writer_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:_live_writer_holds_db",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.opens_cleanly`
fn doctor_admin_opens_cleanly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:_db_opens_cleanly",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.has_structural_damage`
fn doctor_admin_has_structural_damage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._doctor:state_db_has_structural_damage",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.exclusive_repair_guard`
fn doctor_admin_exclusive_repair_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._doctor:_exclusive_repair_db_guard",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_4, part_5] = unpack(world, &entered_3).await?;
            let guard = part_4;
            let guard_error = part_5;
            if guard.is_none() {
                return Err(raised_from(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.admin._doctor:StoreContention",
                        Args::new([
                            call(world, "builtins:str", Args::new([guard_error.clone()])).await?,
                        ]),
                    )
                    .await?,
                    &guard_error,
                )
                .await);
            }
            locals
                .give(
                    call(
                        world,
                        "persistence.sqlite.admin._doctor:SQLiteRepairGuard",
                        Args::new([guard.clone()]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.session_row_count`
fn doctor_admin_session_row_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connect_tracked = world
            .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._doctor:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.admin._doctor:closing",
                Args::new([world
                    .call(
                        &connect_tracked,
                        "__call__",
                        Args::new([call(
                            world,
                            "persistence.sqlite.admin._doctor:read_only_db_uri",
                            Args::new([world.get(&this, "db_path").await?]),
                        )
                        .await?])
                        .with("uri", Val::Bool(true))
                        .with("tracking_path", world.get(&this, "db_path").await?),
                    )
                    .await?]),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                return Ok(Flow::Return(
                    item(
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

/// `persistence.sqlite.admin._doctor:DoctorAdmin.write_health_reason`
fn doctor_admin_write_health_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let should_fix = locals.take("should_fix");
        let state_db_path = world.get(&this, "db_path").await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._doctor:_live_writer_holds_db",
                    Args::new([state_db_path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "persistence.sqlite.admin._doctor:_db_opens_cleanly",
                Args::new([state_db_path.clone()]),
            )
            .await;
        }
        if !world.is_true(&should_fix).await?
            && (ordered(
                world,
                &world
                    .get(
                        &world.call(&state_db_path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &world
                    .look_up("persistence.sqlite.admin._doctor:_WRITE_PROBE_SNAPSHOT_MAX_BYTES")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return world
                .look_up("persistence.sqlite.admin._doctor:WRITE_PROBE_SKIPPED")
                .await;
        }
        let tempfile = world.look_up("tempfile").await?;
        let scope_1 = world
            .call(&tempfile, "TemporaryDirectory", Args::default())
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let tmp = entered_3;
            let scope_4 = call(
                world,
                "persistence.sqlite.admin._doctor:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let snapshot = op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "persistence.sqlite.admin._doctor:Path",
                        Args::new([tmp.clone()]),
                    )
                    .await?,
                    &text("state.db"),
                )
                .await?;
                let connect_tracked = world
                    .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                    .await?;
                let src = world
                    .call(
                        &connect_tracked,
                        "__call__",
                        Args::new([call(
                            world,
                            "persistence.sqlite.admin._doctor:read_only_db_uri",
                            Args::new([state_db_path.clone()]),
                        )
                        .await?])
                        .with("uri", Val::Bool(true))
                        .with("timeout", Val::Float(1.0))
                        .with("tracking_path", state_db_path.clone()),
                    )
                    .await?;
                let done_6 = block(async {
                    let dest = call(
                        world,
                        "sqlite3:connect",
                        Args::new([
                            call(world, "builtins:str", Args::new([snapshot.clone()])).await?
                        ]),
                    )
                    .await?;
                    let done_7 = block(async {
                        world
                            .call(&src, "backup", Args::new([dest.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    block(async {
                        world.call(&dest, "close", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await?;
                    done_7?;
                    Ok(Flow::Next)
                })
                .await;
                block(async {
                    world.call(&src, "close", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await?;
                done_6?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.admin._doctor:_db_opens_cleanly",
                        Args::new([snapshot.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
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

/// `persistence.sqlite.admin._doctor:DoctorAdmin.integrity_check`
fn doctor_admin_integrity_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let deadline_s = locals.take("deadline_s");
        let path = world.get(&this, "db_path").await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(text("absent"));
        }
        let mut deadline_at = Val::None;
        if !deadline_s.is_none() {
            let mut done_1 = block(async {
                deadline_at = op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            call(world, "builtins:float", Args::new([deadline_s.clone()])).await?,
                        ]),
                    )
                    .await?,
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
                        deadline_at = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        let mut row = Val::None;
        let mut done_3 = block(async {
            let connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            let scope_4 = call(
                world,
                "persistence.sqlite.admin._doctor:closing",
                Args::new([world
                    .call(
                        &connect_tracked,
                        "__call__",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?])
                            .with("tracking_path", path.clone()),
                    )
                    .await?]),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let conn = entered_6;
                call(
                    world,
                    "persistence.sqlite.admin._doctor:_install_integrity_check_lease",
                    Args::new([conn.clone()])
                        .with(
                            "phase",
                            world
                                .look_up(
                                    "persistence.sqlite.admin._doctor:_INTEGRITY_CHECK_LEASE_PHASE",
                                )
                                .await?,
                        )
                        .with("deadline_at", deadline_at.clone()),
                )
                .await?;
                row = world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA quick_check(1)")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_7.clone());
                done_3 = block(async {
                    if !deadline_at.is_none()
                        && world
                            .is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?)
                            .await?
                        && (contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("interrupt"),
                        )
                        .await?)
                    {
                        let limit = if !deadline_s.is_none() {
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    call(world, "builtins:float", Args::new([deadline_s.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?
                        } else {
                            Val::Float(0.0)
                        };
                        return Ok(Flow::Return({
                            let mut shown_8 = String::new();
                            shown_8.push_str("check-incomplete: exceeded ");
                            shown_8 += &shown(world, &limit, ' ', "g").await?;
                            shown_8.push_str("s");
                            Val::from(shown_8)
                        }));
                    }
                    return Ok(Flow::Return({
                        let mut shown_9 = String::new();
                        shown_9.push_str("check-failed: ");
                        shown_9 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_9)
                    }));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if !world.is_true(&row).await? || (item(world, &row, &Val::Int(0)).await?.is_none()) {
                text("check-failed: no result")
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            },
        )
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.journal_mode`
fn doctor_admin_journal_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            let scope_2 = call(
                world,
                "persistence.sqlite.admin._doctor:closing",
                Args::new([world
                    .call(
                        &connect_tracked,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "db_path").await?]),
                        )
                        .await?])
                        .with("timeout", Val::Float(1.0))
                        .with("tracking_path", world.get(&this, "db_path").await?),
                    )
                    .await?]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                return Ok(Flow::Return({
                    let first_5 = call(
                        world,
                        "persistence.sqlite.admin._doctor:_on_disk_journal_mode",
                        Args::new([conn.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::None
                    }
                }));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._doctor:logger")
                                .await?,
                            "debug",
                            Args::new([text("Could not read state.db journal mode")])
                                .with("exc_info", error_6.clone()),
                        )
                        .await?;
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

/// `persistence.sqlite.admin._doctor:DoctorAdmin.set_journal_mode`
fn doctor_admin_set_journal_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mode = locals.take("mode");
        let force = locals.take("force");
        world
            .call(
                &this,
                "_require_writable",
                Args::new([text("set_journal_mode")]),
            )
            .await?;
        let target = mode.clone();
        let db_path = world.get(&this, "db_path").await?;
        if !(world
            .is_true(&world.call(&db_path, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._doctor:PermanentStoreError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("No database at ");
                        shown_1 += &shown(world, &db_path, ' ', "").await?;
                        shown_1.push_str(" (nothing to convert).");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut current = Val::None;
        let mut exc = Val::None;
        let mut done_2 = block(async {
            current = call(
                world,
                "persistence.sqlite.admin._doctor:_header_mode",
                Args::new([db_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._doctor:PermanentStoreError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Cannot read ");
                                shown_4 += &shown(world, &db_path, ' ', "").await?;
                                shown_4.push_str(": ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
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
        done_2?;
        if equal(world, &current, &target).await? {
            return Ok(Val::tuple([current.clone(), current.clone()]));
        }
        let refusal = call(
            world,
            "persistence.sqlite.admin._doctor:_refusal",
            Args::new([target.clone(), current.clone()]).with("on_cross_vm_fs", {
                let first_5 = Val::Bool(equal(world, &target, &text("wal")).await?);
                if world.is_true(&first_5).await? {
                    call(
                        world,
                        "persistence.sqlite.admin._doctor:path_on_cross_vm_fs",
                        Args::new([
                            call(world, "builtins:str", Args::new([db_path.clone()])).await?
                        ]),
                    )
                    .await?
                } else {
                    first_5
                }
            }),
        )
        .await?;
        if world.is_true(&refusal).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._doctor:PermanentStoreError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("Refusing to change the journal mode of ");
                        shown_6 += &shown(world, &db_path, ' ', "").await?;
                        shown_6.push_str(": ");
                        shown_6 += &shown(world, &refusal, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &target, &text("wal")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._doctor:is_sqlite_wal_reset_vulnerable",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(world, &call(world, "persistence.sqlite.admin._doctor:PermanentStoreError", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Refusing to enable WAL: the linked SQLite ");
shown_7 += &shown(world, &world.look_up("sqlite3:sqlite_version").await?, ' ', "").await?;
shown_7.push_str(" has the WAL-reset bug (https://sqlite.org/wal.html#walresetbug). Upgrade to 3.51.3+ first.");
Val::from(shown_7) }])).await?).await);
        }
        let mut holders = call(
            world,
            "persistence.sqlite.admin._doctor:foreign_state_db_holders",
            Args::new([db_path.clone()]),
        )
        .await?;
        if world.is_true(&force).await? {
            holders = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &holders).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let holder = thing_10;
                    if !(ordered(
                        world,
                        &item(world, &holder, &Val::Int(0)).await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_8.push(holder.clone());
                }
                all_8
            });
        }
        if world.is_true(&holders).await? {
            let mut lines = list(vec![{
                let mut shown_11 = String::new();
                shown_11.push_str("Refusing to change the journal mode of ");
                shown_11 += &shown(world, &db_path, ' ', "").await?;
                shown_11.push_str(": other processes hold it open (a live switch would destroy their uncheckpointed commits). Stop them and re-run:");
                Val::from(shown_11)
            }]);
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &holders).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let [part_15, part_16] = unpack(world, &thing_14).await?;
                        let pid = part_15;
                        let target_path = part_16;
                        all_12.push({
                            let mut shown_17 = String::new();
                            shown_17.push_str("    pid ");
                            shown_17 += &shown(world, &pid, ' ', "").await?;
                            shown_17.push_str(" — ");
                            shown_17 += &shown(
                                world,
                                &if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                    .await?
                                {
                                    call(
                                        world,
                                        "persistence.sqlite.admin._doctor:describe_holder_pid",
                                        Args::new([pid.clone()]),
                                    )
                                    .await?
                                } else {
                                    text("scan")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_17.push_str(": ");
                            shown_17 += &shown(world, &target_path, ' ', "").await?;
                            Val::from(shown_17)
                        });
                    }
                    all_12
                }),
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._doctor:StoreContention",
                    Args::new([world
                        .call(&text("\n"), "join", Args::new([lines.clone()]))
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        let mut conn = Val::None;
        let mut done_18 = block(async {
            let connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            conn = world
                .call(
                    &connect_tracked,
                    "__call__",
                    Args::new([call(world, "builtins:str", Args::new([db_path.clone()])).await?])
                        .with("timeout", Val::Float(0.0))
                        .with("isolation_level", Val::None)
                        .with("tracking_path", db_path.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_18 {
            let error_19 = error_19.clone();
            if takes(
                world,
                &error_19,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_19.clone());
                done_18 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._doctor:PermanentStoreError",
                            Args::new([{
                                let mut shown_20 = String::new();
                                shown_20.push_str("Cannot open ");
                                shown_20 += &shown(world, &db_path, ' ', "").await?;
                                shown_20.push_str(": ");
                                shown_20 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_20)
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
        done_18?;
        let mut reported = Val::None;
        let done_21 = block(async {
            let mut done_22 = block(async {
                reported = call(
                    world,
                    "persistence.sqlite.admin._doctor:_set_journal_mode_no_wait",
                    Args::new([
                        conn.clone(),
                        world.call(&target, "upper", Args::default()).await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_23) = &done_22 {
                let error_23 = error_23.clone();
                if takes(
                    world,
                    &error_23,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_23.clone());
                    done_22 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.admin._doctor:StoreContention",
                                Args::new([{
                                    let mut shown_24 = String::new();
                                    shown_24.push_str("journal_mode=");
                                    shown_24 += &shown(
                                        world,
                                        &world.call(&target, "upper", Args::default()).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_24.push_str(" refused: ");
                                    shown_24 += &shown(world, &exc, ' ', "").await?;
                                    shown_24.push_str(
                                        " (another opener appeared; nothing was changed)",
                                    );
                                    Val::from(shown_24)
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
            done_22?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_21?;
        let mut after = Val::None;
        let mut done_26 = block(async {
            after = call(
                world,
                "persistence.sqlite.admin._doctor:_header_mode",
                Args::new([db_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_27) = &done_26 {
            let error_27 = error_27.clone();
            if takes(world, &error_27, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_27.clone());
                done_26 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._doctor:PermanentStoreError",
                            Args::new([{
                                let mut shown_28 = String::new();
                                shown_28.push_str("Cannot re-read ");
                                shown_28 += &shown(world, &db_path, ' ', "").await?;
                                shown_28.push_str(" after the switch: ");
                                shown_28 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_28)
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
        done_26?;
        if !equal(world, &after, &target).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._doctor:PermanentStoreError",
                    Args::new([{
                        let mut shown_29 = String::new();
                        shown_29.push_str("SQLite reported journal_mode=");
                        shown_29 += &shown(
                            world,
                            &{
                                let first_30 = reported.clone();
                                if world.is_true(&first_30).await? {
                                    first_30
                                } else {
                                    text("?")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_29.push_str(" but the file header reads ");
                        shown_29 += &shown(world, &after, ' ', "").await?;
                        shown_29.push_str("; not converted.");
                        Val::from(shown_29)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([current.clone(), after.clone()]))
    })
}

/// `persistence.sqlite.admin._doctor:DoctorAdmin.repair_schema`
fn doctor_admin_repair_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backup = locals.take("backup");
        world
            .call(
                &this,
                "_require_writable",
                Args::new([text("repair_schema")]),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._doctor:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.admin._doctor:repair_state_db_schema",
                    Args::new([world.get(&this, "db_path").await?]).with("backup", backup.clone()),
                )
                .await?,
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

/// `persistence.sqlite.admin._doctor:DoctorAdmin.change_stamp`
fn doctor_admin_change_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db_path = world.get(&this, "db_path").await?;
        call(
            world,
            "persistence.sqlite.admin._doctor:_newest_mtime_ns",
            Args::new([Val::tuple([
                db_path.clone(),
                world
                    .call(
                        &db_path,
                        "with_name",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 +=
                                &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
                            shown_1.push_str("-wal");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            ])]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.admin._doctor:_header_mode", header_mode),
    code!("persistence.sqlite.admin._doctor:_refusal", refusal),
    code!(
        "persistence.sqlite.admin._doctor:_watcher_mtime_ns",
        watcher_mtime_ns
    ),
    code!(
        "persistence.sqlite.admin._doctor:_newest_mtime_ns",
        newest_mtime_ns
    ),
    code!(
        "persistence.sqlite.admin._doctor:SQLiteRepairGuard.__init__",
        sqlite_repair_guard_init
    ),
    code!(
        "persistence.sqlite.admin._doctor:SQLiteRepairGuard.wal_checkpoint_passive",
        sqlite_repair_guard_wal_checkpoint_passive
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.stats",
        doctor_admin_stats
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.holder_count",
        doctor_admin_holder_count
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.deleted_sidecar_holders",
        doctor_admin_deleted_sidecar_holders
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.foreign_holders",
        doctor_admin_foreign_holders
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.held_refusal",
        doctor_admin_held_refusal
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.live_writer_holds",
        doctor_admin_live_writer_holds
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.opens_cleanly",
        doctor_admin_opens_cleanly
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.has_structural_damage",
        doctor_admin_has_structural_damage
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.exclusive_repair_guard",
        doctor_admin_exclusive_repair_guard
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.session_row_count",
        doctor_admin_session_row_count
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.write_health_reason",
        doctor_admin_write_health_reason
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.integrity_check",
        doctor_admin_integrity_check
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.journal_mode",
        doctor_admin_journal_mode
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.set_journal_mode",
        doctor_admin_set_journal_mode
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.repair_schema",
        doctor_admin_repair_schema
    ),
    code!(
        "persistence.sqlite.admin._doctor:DoctorAdmin.change_stamp",
        doctor_admin_change_stamp
    ),
];
