//! `persistence.sqlite.admin._reconcile` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._reconcile:schema_drift_reason`
fn schema_drift_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._reconcile:closing",
            Args::new([call(
                world,
                "persistence.sqlite.admin._reconcile:_connect_tracked_db",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world.call(&path, "resolve", Args::default()).await?,
                            "as_uri",
                            Args::default(),
                        )
                        .await?,
                    &text("?mode=ro"),
                )
                .await?])
                .with("uri", Val::Bool(true))
                .with("tracking_path", path.clone()),
            )
            .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.admin._reconcile:declared_schema_drift",
                    Args::new([conn.clone(), world.get(&path, "parent").await?]),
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

/// `persistence.sqlite.admin._reconcile:_reconcile_snapshot`
fn reconcile_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let guard = locals.take("guard");
        let copy_database_snapshot = world
            .look_up("persistence.sqlite._state.repair:_copy_database_snapshot")
            .await?;
        let db_opens_cleanly = world
            .look_up("persistence.sqlite._state.repair:_db_opens_cleanly")
            .await?;
        let repair_conn = world
            .look_up("persistence.sqlite._state.repair:_repair_conn")
            .await?;
        let repair_scratch_space_error = world
            .look_up("persistence.sqlite._state.repair:_repair_scratch_space_error")
            .await?;
        let unlink_db_triple = world
            .look_up("persistence.sqlite._state.repair:_unlink_db_triple")
            .await?;
        let scratch = world
            .call(
                &path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&path, "name").await?,
                    &text(".reconcile-scratch"),
                )
                .await?]),
            )
            .await?;
        let mut error = Val::None;
        if world
            .is_true(&{
                error = world
                    .call(
                        &repair_scratch_space_error,
                        "__call__",
                        Args::new([path.clone()]),
                    )
                    .await?;
                error.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:RuntimeError", Args::new([error.clone()])).await?,
            )
            .await);
        }
        if world
            .is_true(&{
                error = world
                    .call(&unlink_db_triple, "__call__", Args::new([scratch.clone()]))
                    .await?;
                error.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:RuntimeError", Args::new([error.clone()])).await?,
            )
            .await);
        }
        let done_1 = block(async {
            world
                .call(
                    &copy_database_snapshot,
                    "__call__",
                    Args::new([path.clone(), scratch.clone()])
                        .with("source_connection", guard.clone()),
                )
                .await?;
            let scope_2 = world
                .call(&repair_conn, "__call__", Args::new([scratch.clone()]))
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                call(
                    world,
                    "persistence.sqlite.admin._reconcile:_require_history_tables",
                    Args::new([conn.clone()]),
                )
                .await?;
                call(
                    world,
                    "persistence.sqlite.admin._reconcile:apply_declared_schema",
                    Args::new([
                        world.call(&conn, "cursor", Args::default()).await?,
                        world.get(&path, "parent").await?,
                    ]),
                )
                .await?;
                world.call(&conn, "commit", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            let mut reason = Val::None;
            if world
                .is_true(&{
                    reason = call(
                        world,
                        "persistence.sqlite.admin._reconcile:schema_drift_reason",
                        Args::new([scratch.clone()]),
                    )
                    .await?;
                    reason.clone()
                })
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("schema reconciliation incomplete: ");
                            shown_5 += &shown(world, &reason, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(&{
                    reason = world
                        .call(&db_opens_cleanly, "__call__", Args::new([scratch.clone()]))
                        .await?;
                    reason.clone()
                })
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("reconciled snapshot is unhealthy: ");
                            shown_6 += &shown(world, &reason, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &copy_database_snapshot,
                    "__call__",
                    Args::new([scratch.clone(), path.clone()])
                        .with("destination_connection", guard.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if world
                .is_true(&{
                    error = world
                        .call(&unlink_db_triple, "__call__", Args::new([scratch.clone()]))
                        .await?;
                    error.clone()
                })
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._reconcile:logger")
                            .await?,
                        "warning",
                        Args::new([
                            text("Could not remove reconciliation snapshot: %s"),
                            error.clone(),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_require_history_tables`
fn require_history_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let tables = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT name FROM sqlite_master WHERE type='table'")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_1
        })
        .await?;
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &set(world, vec![text("sessions"), text("messages")]).await?,
                    &tables,
                )
                .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("canonical history tables are missing; use sessions recover, not additive reconciliation")])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_reconcile_locked`
fn reconcile_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let backup = locals.take("backup");
        let report = locals.take("report");
        let backup_db_file = world
            .look_up("persistence.sqlite._state.repair:_backup_db_file")
            .await?;
        let db_opens_cleanly = world
            .look_up("persistence.sqlite._state.repair:_db_opens_cleanly")
            .await?;
        let exclusive_repair_db_guard = world
            .look_up("persistence.sqlite._state.repair:_exclusive_repair_db_guard")
            .await?;
        let live_writer_holds_db = world
            .look_up("persistence.sqlite._state.repair:_live_writer_holds_db")
            .await?;
        if world
            .is_true(
                &world
                    .call(&live_writer_holds_db, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "a live writer still holds state.db; stop it and retry",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._reconcile:closing",
            Args::new([call(
                world,
                "persistence.sqlite.admin._reconcile:_connect_tracked_db",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world.call(&path, "resolve", Args::default()).await?,
                            "as_uri",
                            Args::default(),
                        )
                        .await?,
                    &text("?mode=ro"),
                )
                .await?])
                .with("uri", Val::Bool(true))
                .with("tracking_path", path.clone()),
            )
            .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            call(
                world,
                "persistence.sqlite.admin._reconcile:_require_history_tables",
                Args::new([conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if call(
            world,
            "persistence.sqlite.admin._reconcile:schema_drift_reason",
            Args::new([path.clone()]),
        )
        .await?
        .is_none()
        {
            world
                .call(
                    &report,
                    "update",
                    Args::default()
                        .with("repaired", Val::Bool(true))
                        .with("strategy", text("already_healthy")),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut reason = Val::None;
        if world
            .is_true(&{
                reason = world
                    .call(&db_opens_cleanly, "__call__", Args::new([path.clone()]))
                    .await?;
                reason.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:RuntimeError", Args::new([reason.clone()])).await?,
            )
            .await);
        }
        let mut error = Val::None;
        if world.is_true(&backup).await? {
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(&backup_db_file, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?;
            let bpath = part_4;
            error = part_5;
            if bpath.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("pre-repair backup refused: ");
                            shown_6 += &shown(world, &error, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &report,
                &text("backup_path"),
                call(world, "builtins:str", Args::new([bpath.clone()])).await?,
            )
            .await?;
        }
        let scope_7 = world
            .call(
                &exclusive_repair_db_guard,
                "__call__",
                Args::new([path.clone()]),
            )
            .await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
            let [part_10, part_11] = unpack(world, &entered_9).await?;
            let guard = part_10;
            error = part_11;
            if guard.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12.push_str(
                                "could not acquire exclusive state.db repair ownership: ",
                            );
                            shown_12 += &shown(world, &error, ' ', "").await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "persistence.sqlite.admin._reconcile:_reconcile_snapshot",
                Args::new([path.clone(), guard.clone()]),
            )
            .await?;
            world
                .call(
                    &report,
                    "update",
                    Args::default()
                        .with("repaired", Val::Bool(true))
                        .with("strategy", text("reconcile_declarative_schema")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:canonical_home`
fn canonical_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "persistence.sqlite.admin._reconcile:Path",
            Args::new([call(
                world,
                "posixpath:normcase",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "persistence.sqlite.admin._reconcile:Path",
                                        Args::new([home.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._reconcile:_canonical_hermes_home`
fn canonical_hermes_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.admin._reconcile:Path",
                            Args::new([path.clone()]),
                        )
                        .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?,
                "resolve",
                Args::default().with("strict", Val::Bool(false)),
            )
            .await
    })
}

/// `persistence.sqlite.admin._reconcile:_same_hermes_home`
fn same_hermes_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        let left_c = call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "persistence.sqlite.admin._reconcile:_canonical_hermes_home",
                    Args::new([left.clone()]),
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::Bool(
            equal(
                world,
                &left_c,
                &call(
                    world,
                    "posixpath:normcase",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "persistence.sqlite.admin._reconcile:_canonical_hermes_home",
                            Args::new([right.clone()]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._reconcile:_profile_label_for_home`
fn profile_label_for_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut canonical = Val::None;
        let mut done_1 = block(async {
            canonical = call(
                world,
                "persistence.sqlite.admin._reconcile:_canonical_hermes_home",
                Args::new([home.clone()]),
            )
            .await?;
            Ok(Flow::Next)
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
        if (equal(
            world,
            &world.get(&canonical, "parent.name").await?,
            &text("profiles"),
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._reconcile:_PROFILE_LABEL_RE")
                                .await?,
                            "match",
                            Args::new([world.get(&canonical, "name").await?]),
                        )
                        .await?,
                )
                .await?
        {
            return world.get(&canonical, "name").await;
        }
        let default_homes = Val::tuple([
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.admin._reconcile:hermes_constants")
                        .await?,
                    "get_default_hermes_root",
                )
                .await?,
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.admin._reconcile:hermes_constants")
                        .await?,
                    "_get_platform_default_hermes_home",
                )
                .await?,
        ]);
        let mut each_3 = Each::of(world, &default_homes).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let default_home = thing_4;
            let scope_5 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.admin._reconcile:_same_hermes_home",
                            Args::new([
                                canonical.clone(),
                                world
                                    .call(&default_home, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(text("default")));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_read_json_file`
fn read_json_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let bare_pid_ok = locals.take("bare_pid_ok");
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = world
                .call(
                    &world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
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
                    world.name("builtins:UnicodeDecodeError")?,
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
        if !world.is_true(&raw).await? {
            return Ok(Val::None);
        }
        let mut payload = Val::None;
        let mut done_3 = block(async {
            payload = call(world, "json:loads", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("json:JSONDecodeError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    payload = Val::None;
                    if world.is_true(&bare_pid_ok).await? {
                        let scope_5 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.name("builtins:ValueError")?]),
                        )
                        .await?;
                        enter(world, &scope_5).await?;
                        let done_6 = block(async {
                            payload = call(world, "builtins:int", Args::new([raw.clone()])).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        leave(world, &scope_5, done_6).await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if world.is_true(&bare_pid_ok).await?
            && world
                .is_instance(&payload, &world.name("builtins:int")?)
                .await?
        {
            return Ok({
                let new_7 = NewDict::default();
                new_7.put(text("pid"), payload.clone());
                new_7.done()
            });
        }
        Ok(
            if world
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
            {
                payload.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.admin._reconcile:_repair_command`
fn repair_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let label = call(
            world,
            "persistence.sqlite.admin._reconcile:_profile_label_for_home",
            Args::new([home.clone()]),
        )
        .await?;
        if equal(world, &label, &text("default")).await? {
            return Ok(text("hermes sessions repair"));
        }
        if world.is_true(&label).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("hermes -p ");
                shown_1 += &shown(world, &label, ' ', "").await?;
                shown_1.push_str(" sessions repair");
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("HERMES_HOME=");
            shown_2 += &shown(world, &home, ' ', "").await?;
            shown_2.push_str(" hermes sessions repair");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.admin._reconcile:_owner_remedy`
fn owner_remedy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let label = call(
            world,
            "persistence.sqlite.admin._reconcile:_profile_label_for_home",
            Args::new([home.clone()]),
        )
        .await?;
        if world.is_true(&label).await? && (!equal(world, &label, &text("default")).await?) {
            return Ok(Val::tuple([label.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("hermes -p ");
                shown_1 += &shown(world, &label, ' ', "").await?;
                shown_1.push_str(" gateway restart");
                Val::from(shown_1)
            }]));
        }
        Ok(Val::tuple([
            {
                let first_2 = label.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    call(world, "builtins:str", Args::new([home.clone()])).await?
                }
            },
            text("hermes gateway restart"),
        ]))
    })
}

/// `persistence.sqlite.admin._reconcile:_owning_gateway_restart`
fn owning_gateway_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let record = {
            let first_1 = call(
                world,
                "persistence.sqlite.admin._reconcile:_read_json_file",
                Args::new([op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "persistence.sqlite.admin._reconcile:canonical_home",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    &text("gateway.lock"),
                )
                .await?])
                .with("bare_pid_ok", Val::Bool(true)),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let owner_home = world
            .call(&record, "get", Args::new([text("hermes_home")]))
            .await?;
        if world
            .is_instance(&owner_home, &world.name("builtins:str")?)
            .await?
            && world.is_true(&owner_home).await?
            && (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:canonical_home",
                    Args::new([call(
                        world,
                        "persistence.sqlite.admin._reconcile:Path",
                        Args::new([owner_home.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:canonical_home",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return item(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:_owner_remedy",
                    Args::new([call(
                        world,
                        "persistence.sqlite.admin._reconcile:Path",
                        Args::new([owner_home.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await;
        }
        item(
            world,
            &call(
                world,
                "persistence.sqlite.admin._reconcile:_owner_remedy",
                Args::new([home.clone()]),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `persistence.sqlite.admin._reconcile:_lockless_gateway_holder`
fn lockless_gateway_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let looks_like_hermes = world
            .look_up("persistence.sqlite._state.holders:_looks_like_hermes")
            .await?;
        let read_proc_argv = world
            .look_up("persistence.sqlite._state.holders:_read_proc_argv")
            .await?;
        let describe_holder_pid = world
            .look_up("persistence.sqlite._state.holders:describe_holder_pid")
            .await?;
        let foreign_state_db_holders = world
            .look_up("persistence.sqlite._state.holders:foreign_state_db_holders")
            .await?;
        let mut psutil = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &foreign_state_db_holders,
                    "__call__",
                    Args::new([path.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pid = part_3;
            let _target = part_4;
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                continue;
            }
            let mut argv = world
                .call(&read_proc_argv, "__call__", Args::new([pid.clone()]))
                .await?;
            if argv.is_none() {
                let mut done_5 = block(async {
                    psutil = world.look_up("psutil").await?;
                    argv = {
                        let first_6 = world
                            .call(
                                &world
                                    .call(&psutil, "Process", Args::new([pid.clone()]))
                                    .await?,
                                "cmdline",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::None
                        }
                    };
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_5 {
                    let error_7 = error_7.clone();
                    if takes(
                        world,
                        &error_7,
                        &Val::tuple([
                            world.name("builtins:ImportError")?,
                            world.name("builtins:OSError")?,
                            world.get(&psutil, "Error").await?,
                        ]),
                    )
                    .await?
                    {
                        done_5 = block(async {
                            argv = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_5?;
            }
            if world.is_true(&argv).await?
                && world
                    .is_true(
                        &world
                            .call(&looks_like_hermes, "__call__", Args::new([argv.clone()]))
                            .await?,
                    )
                    .await?
                && (contains(
                    world,
                    &item(
                        world,
                        &argv,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                    &text("gateway"),
                )
                .await?)
            {
                return world
                    .call(&describe_holder_pid, "__call__", Args::new([pid.clone()]))
                    .await;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.__init__`
fn budget_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seconds = locals.take("seconds");
        let time = world.look_up("time").await?;
        world
            .set(&this, "_clock", world.get(&time, "monotonic").await?)
            .await?;
        world
            .set(
                &this,
                "deadline",
                op(
                    world,
                    Op::Add,
                    &world.call(&this, "_clock", Args::default()).await?,
                    &seconds,
                )
                .await?,
            )
            .await?;
        world.set(&this, "expired", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.remaining`
fn budget_remaining(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &world.get(&this, "deadline").await?,
                    &world.call(&this, "_clock", Args::default()).await?,
                )
                .await?,
                Val::Float(0.0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.busy_timeout`
fn budget_busy_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:max",
            Args::new([
                world.call(&this, "remaining", Args::default()).await?,
                Val::Float(0.05),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.arm`
fn budget_arm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let conn = locals.take("conn");
        let progress = world.closure(
            "persistence.sqlite.admin._reconcile:_Budget.arm.<locals>.progress",
            &[],
            budget_arm_progress,
            vec![],
            &[("self", &this)],
        );
        world
            .call(
                &conn,
                "set_progress_handler",
                Args::new([
                    progress.clone(),
                    world
                        .look_up("persistence.sqlite.admin._reconcile:_BUDGET_PROGRESS_OPS")
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.arm.<locals>.progress`
fn budget_arm_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        if ordered(
            world,
            &world.call(&this.get(), "_clock", Args::default()).await?,
            &world.get(&this.get(), "deadline").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            let new_1 = Val::Bool(true);
            world.set(&this.get(), "expired", new_1).await?;
            return Ok(Val::Int(1));
        }
        Ok(Val::Int(0))
    })
}

/// `persistence.sqlite.admin._reconcile:_Budget.check`
fn budget_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "expired").await?).await?
            || (ordered(
                world,
                &world.call(&this, "remaining", Args::default()).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            world.set(&this, "expired", Val::Bool(true)).await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:BrowseBudgetExceeded",
                    Args::new([text("browse schema catch-up exceeded its time budget")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_apply_additive_schema`
fn apply_additive_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut budget = locals.take("budget");
        let reapply_durability_barriers = world
            .look_up("persistence.sqlite._state.repair:_reapply_durability_barriers")
            .await?;
        let schema_not_built = world
            .look_up("persistence.sqlite._state.repair:_schema_not_built")
            .await?;
        budget = {
            let first_1 = budget.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.admin._reconcile:_Budget",
                    Args::new([world
                        .look_up("persistence.sqlite.admin._reconcile:BROWSE_RECONCILE_BUDGET_S")
                        .await?]),
                )
                .await?
            }
        };
        world.call(&budget, "check", Args::default()).await?;
        let scope_2 = call(
            world,
            "persistence.sqlite.admin._reconcile:closing",
            Args::new([call(
                world,
                "persistence.sqlite.admin._reconcile:_connect_tracked_db",
                Args::new([path.clone()])
                    .with("tracking_path", path.clone())
                    .with(
                        "timeout",
                        world.call(&budget, "busy_timeout", Args::default()).await?,
                    )
                    .with("isolation_level", Val::None),
            )
            .await?]),
        )
        .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let conn = entered_4;
            world
                .call(
                    &reapply_durability_barriers,
                    "__call__",
                    Args::new([conn.clone()]),
                )
                .await?;
            world
                .call(&budget, "arm", Args::new([conn.clone()]))
                .await?;
            world
                .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                .await?;
            let mut exc = Val::None;
            let mut done_5 = block(async {
                let cursor = world.call(&conn, "cursor", Args::default()).await?;
                call(
                    world,
                    "persistence.sqlite.admin._reconcile:apply_declared_schema",
                    Args::new([cursor.clone(), world.get(&path, "parent").await?]),
                )
                .await?;
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.admin._reconcile:schema_read_probe_statements",
                        Args::new([world.get(&path, "parent").await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let statement = thing_7;
                    let mut done_8 = block(async {
                        world
                            .call(
                                &world
                                    .call(&cursor, "execute", Args::new([statement.clone()]))
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_9) = &done_8 {
                        let error_9 = error_9.clone();
                        if takes(
                            world,
                            &error_9,
                            &world.look_up("sqlite3:OperationalError").await?,
                        )
                        .await?
                        {
                            exc = Val::from(error_9.clone());
                            done_8 = block(async {
                                if world
                                    .is_true(
                                        &world
                                            .call(
                                                &schema_not_built,
                                                "__call__",
                                                Args::new([exc.clone()]),
                                            )
                                            .await?,
                                    )
                                    .await?
                                {
                                    return Err(raised_from(
                                        world,
                                        &call(
                                            world,
                                            "persistence.sqlite.admin._reconcile:DeclarativeDrift",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([exc.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                        &exc,
                                    )
                                    .await);
                                }
                                return Err(error_9.clone());
                            })
                            .await;
                        }
                    }
                    done_8?;
                }
                world.call(&budget, "check", Args::default()).await?;
                world
                    .call(&conn, "execute", Args::new([text("COMMIT")]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_5 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:BaseException")?).await? {
                    exc = Val::from(error_10.clone());
                    done_5 = block(async {
                        let scope_11 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.look_up("sqlite3:Error").await?]),
                        )
                        .await?;
                        enter(world, &scope_11).await?;
                        let done_12 = block(async {
                            world
                                .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        leave(world, &scope_11, done_12).await?;
                        if world.is_true(&world.get(&budget, "expired").await?).await?
                            && world
                                .is_instance(
                                    &exc,
                                    &world.look_up("sqlite3:OperationalError").await?,
                                )
                                .await?
                        {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.admin._reconcile:BrowseBudgetExceeded",
                                    Args::new([text(
                                        "browse schema catch-up exceeded its time budget",
                                    )]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        }
                        return Err(error_10.clone());
                    })
                    .await;
                }
            }
            done_5?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_LaggingStoreDamaged.__init__`
fn lagging_store_damaged_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let detail = locals.take("detail");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "persistence.sqlite.admin._reconcile:_LaggingStoreDamaged",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("database disk image is malformed (integrity_check: ");
                    shown_1 += &shown(world, &detail, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_integrity_problem`
fn integrity_problem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let budget = locals.take("budget");
        world.call(&budget, "check", Args::default()).await?;
        let mut rows = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.admin._reconcile:closing",
                Args::new([call(
                    world,
                    "persistence.sqlite.admin._reconcile:_connect_tracked_db",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &world.call(&path, "resolve", Args::default()).await?,
                                "as_uri",
                                Args::default(),
                            )
                            .await?,
                        &text("?mode=ro"),
                    )
                    .await?])
                    .with("uri", Val::Bool(true))
                    .with("tracking_path", path.clone())
                    .with(
                        "timeout",
                        world.call(&budget, "busy_timeout", Args::default()).await?,
                    ),
                )
                .await?]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                world
                    .call(&budget, "arm", Args::new([conn.clone()]))
                    .await?;
                rows = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("PRAGMA integrity_check(3)")]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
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
            if takes(
                world,
                &error_5,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    if world.is_true(&world.get(&budget, "expired").await?).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.admin._reconcile:BrowseBudgetExceeded",
                                Args::new([text(
                                    "integrity check exceeded the browse time budget",
                                )]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    let is_malformed_db_error = world
                        .look_up("storage_errors:is_malformed_db_error")
                        .await?;
                    if world
                        .is_true(
                            &world
                                .call(&is_malformed_db_error, "__call__", Args::new([exc.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        ));
                    }
                    return Err(error_5.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&budget, "check", Args::default()).await?;
        let problems = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &rows).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let r = thing_8;
                if !(world.is_true(&r).await?
                    && (!equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &r, &Val::Int(0)).await?]),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("ok"),
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &r, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_6
        });
        Ok({
            let first_9 = world
                .call(
                    &text("; "),
                    "join",
                    Args::new([item(
                        world,
                        &problems,
                        &slice(world, Val::None, Val::Int(3), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                Val::None
            }
        })
    })
}

/// `persistence.sqlite.admin._reconcile:_store_signature`
fn store_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let out = list(vec![]);
        let mut st = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                path.clone(),
                world
                    .call(
                        &path,
                        "with_name",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world.get(&path, "name").await?,
                            &text("-wal"),
                        )
                        .await?]),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let p = thing_2;
            let mut done_3 = block(async {
                st = world.call(&p, "stat", Args::default()).await?;
                world
                    .call(
                        &out,
                        "append",
                        Args::new([Val::tuple([
                            world.get(&st, "st_size").await?,
                            world.get(&st, "st_mtime_ns").await?,
                        ])]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        world.call(&out, "append", Args::new([Val::None])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
        }
        call(world, "builtins:tuple", Args::new([out.clone()])).await
    })
}

/// `persistence.sqlite.admin._reconcile:_path_scan_lock`
fn path_scan_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let key = call(
            world,
            "builtins:str",
            Args::new([world.call(&path, "resolve", Args::default()).await?]),
        )
        .await?;
        let scope_1 = world
            .look_up("persistence.sqlite.admin._reconcile:_scan_guard")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._reconcile:_scan_locks")
                            .await?,
                        "setdefault",
                        Args::new([
                            key.clone(),
                            call(world, "threading:Lock", Args::default()).await?,
                        ]),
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

/// `persistence.sqlite.admin._reconcile:_reserving`
fn reserving(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let exclusive_maintenance = world
            .look_up("gateway.runtime_ownership:exclusive_maintenance")
            .await?;
        let scope_1 = call(world, "contextlib:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let stack = entered_3;
let mut done_4 = block(async {
world.call(&stack, "enter_context", Args::new([world.call(&exclusive_maintenance, "__call__", Args::new([list(vec![home.clone()])]).with("purpose", world.look_up("persistence.sqlite.admin._reconcile:BROWSE_RECONCILE_PURPOSE").await?)).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
let exc = Val::from(error_5.clone());
done_4 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("Session store is behind this Hermes version, but its gateway.lock cannot be used (");
shown_6 += &shown(world, &exc, ' ', "").await?;
shown_6.push_str("); nothing was changed.");
Val::from(shown_6) }])).await?, &exc).await);
}).await;
}
}
done_4?;
locals.give(Val::None).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_reserve_for_ddl`
fn reserve_for_ddl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let path = locals.take("path");
        let owned = locals.take("owned");
        let time = world.look_up("time").await?;
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let live_runtime_owner = world
            .look_up("gateway.runtime_ownership:live_runtime_owner")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world.call(&time, "monotonic", Args::default()).await?,
                &world
                    .look_up("persistence.sqlite.admin._reconcile:BROWSE_RECONCILE_BUDGET_S")
                    .await?,
            )
            .await?,
            &Val::Float(0.5),
        )
        .await?;
        let scope_1 = call(world, "contextlib:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let stack = entered_3;
let mut exc = Val::None;
let mut pending = Val::None;
loop {
let mut done_4 = block(async {
world.call(&stack, "enter_context", Args::new([call(world, "persistence.sqlite.admin._reconcile:_reserving", Args::new([home.clone()])).await?])).await?;
return Ok(Flow::Break);
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &ownershipconflict).await? {
exc = Val::from(error_5.clone());
done_4 = block(async {
pending = call(world, "persistence.sqlite.admin._reconcile:schema_drift_reason", Args::new([path.clone()])).await?;
if pending.is_none() {
return Ok(Flow::Break);
}
if !world.call(&live_runtime_owner, "__call__", Args::new([home.clone()])).await?.is_none() {
return Err(raised_from(world, &world.call(&owned, "__call__", Args::new([pending.clone()])).await?, &exc).await);
}
if ordered(world, &world.call(&time, "monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await? {
return Err(raised_from(world, &call(world, "persistence.sqlite.admin._reconcile:_SiblingStillBusy", Args::new([pending.clone()])).await?, &exc).await);
}
world.call(&time, "sleep", Args::new([world.look_up("persistence.sqlite.admin._reconcile:_BROWSE_SIBLING_POLL_S").await?])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Break => break,
Flow::Next | Flow::Return(_) | Flow::Continue => {}
}
}
locals.give(Val::Bool(call(world, "persistence.sqlite.admin._reconcile:schema_drift_reason", Args::new([path.clone()])).await?.is_none())).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._reconcile:_verify_clean_before_lock`
fn verify_clean_before_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let too_slow = locals.take("too_slow");
        let storage_corrupt = world
            .look_up("persistence.sqlite._state.health:STORAGE_CORRUPT")
            .await?;
        let mark_storage_corrupt = world
            .look_up("persistence.sqlite._state.health:mark_storage_corrupt")
            .await?;
        let storage_corrupt_reason = world
            .look_up("persistence.sqlite._state.health:storage_corrupt_reason")
            .await?;
        let storage_state = world
            .look_up("persistence.sqlite._state.health:storage_state")
            .await?;
        if equal(
            world,
            &world
                .call(&storage_state, "__call__", Args::new([path.clone()]))
                .await?,
            &storage_corrupt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:_LaggingStoreDamaged",
                    Args::new([{
                        let first_1 = world
                            .call(
                                &storage_corrupt_reason,
                                "__call__",
                                Args::new([path.clone()]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("latched corrupt")
                        }
                    }]),
                )
                .await?,
            )
            .await);
        }
        let key = call(
            world,
            "builtins:str",
            Args::new([world.call(&path, "resolve", Args::default()).await?]),
        )
        .await?;
        let signature = call(
            world,
            "persistence.sqlite.admin._reconcile:_store_signature",
            Args::new([path.clone()]),
        )
        .await?;
        if equal(
            world,
            &world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._reconcile:_scan_too_slow")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?,
            &signature,
        )
        .await?
        {
            return Err(raised(
                world,
                &world.call(&too_slow, "__call__", Args::default()).await?,
            )
            .await);
        }
        let mut problem = Val::None;
        let mut done_2 = block(async {
            problem = call(
                world,
                "persistence.sqlite.admin._reconcile:_integrity_problem",
                Args::new([
                    path.clone(),
                    call(
                        world,
                        "persistence.sqlite.admin._reconcile:_Budget",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.admin._reconcile:BROWSE_INTEGRITY_BUDGET_S",
                            )
                            .await?]),
                    )
                    .await?,
                ]),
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
                &world
                    .look_up("persistence.sqlite.admin._reconcile:BrowseBudgetExceeded")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    let new_4 = signature.clone();
                    put_item(
                        world,
                        &world
                            .look_up("persistence.sqlite.admin._reconcile:_scan_too_slow")
                            .await?,
                        &key,
                        new_4,
                    )
                    .await?;
                    return Err(raised_from(
                        world,
                        &world.call(&too_slow, "__call__", Args::default()).await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_2?;
        if world.is_true(&problem).await? {
            world
                .call(
                    &mark_storage_corrupt,
                    "__call__",
                    Args::new([path.clone(), problem.clone()]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:_LaggingStoreDamaged",
                    Args::new([problem.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(signature.clone())
    })
}

/// `persistence.sqlite.admin._reconcile:reconcile_drift_for_browse`
fn reconcile_drift_for_browse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let live_runtime_owner = Shared::of(
            world
                .look_up("gateway.runtime_ownership:live_runtime_owner")
                .await?,
        );
        let reason = Shared::of(
            call(
                world,
                "persistence.sqlite.admin._reconcile:schema_drift_reason",
                Args::new([path.clone()]),
            )
            .await?,
        );
        if reason.get().is_none() {
            return Ok(Val::Bool(false));
        }
        let mut exc = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._reconcile:closing",
            Args::new([call(
                world,
                "persistence.sqlite.admin._reconcile:_connect_tracked_db",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world.call(&path, "resolve", Args::default()).await?,
                            "as_uri",
                            Args::default(),
                        )
                        .await?,
                    &text("?mode=ro"),
                )
                .await?])
                .with("uri", Val::Bool(true))
                .with("tracking_path", path.clone()),
            )
            .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let mut done_4 = block(async {
call(world, "persistence.sqlite.admin._reconcile:_require_history_tables", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:RuntimeError")?).await? {
exc = Val::from(error_5.clone());
done_4 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("Session store is missing its history tables (");
shown_6 += &shown(world, &reason.get(), ' ', "").await?;
shown_6.push_str("); this is not upgrade drift. Run `hermes sessions recover`.");
Val::from(shown_6) }])).await?, &exc).await);
}).await;
}
}
done_4?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let home = Shared::of(world.get(&path, "parent").await?);
        let [part_7, part_8] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._reconcile:_owner_remedy",
                Args::new([home.get()]),
            )
            .await?,
        )
        .await?;
        let label = Shared::of(part_7);
        let _unused = part_8;
        let owned = Shared::of(world.closure(
            "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.owned",
            &[],
            reconcile_drift_for_browse_owned,
            vec![
                Param {
                    name: "drift",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "holder",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[("home", &home), ("label", &label)],
        ));
        let too_slow = world.closure(
            "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.too_slow",
            &[],
            reconcile_drift_for_browse_too_slow,
            vec![],
            &[
                ("home", &home),
                ("label", &label),
                ("live_runtime_owner", &live_runtime_owner),
                ("owned", &owned),
                ("reason", &reason),
            ],
        );
        let mut done_9 = block(async {
            let scope_10 = call(
                world,
                "persistence.sqlite.admin._reconcile:_reserving",
                Args::new([home.get()]),
            )
            .await?;
            enter(world, &scope_10).await?;
            let done_11 = block(async { Ok(Flow::Next) }).await;
            leave(world, &scope_10, done_11).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_9 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &ownershipconflict).await? {
                exc = Val::from(error_12.clone());
                done_9 = block(async {
                    if !world
                        .call(
                            &live_runtime_owner.get(),
                            "__call__",
                            Args::new([home.get()]),
                        )
                        .await?
                        .is_none()
                    {
                        return Err(raised_from(
                            world,
                            &world
                                .call(&owned.get(), "__call__", Args::new([reason.get()]))
                                .await?,
                            &exc,
                        )
                        .await);
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_9?;
        let mut holder = Val::None;
        if world
            .is_true(&{
                holder = call(
                    world,
                    "persistence.sqlite.admin._reconcile:_lockless_gateway_holder",
                    Args::new([path.clone()]),
                )
                .await?;
                holder.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &owned.get(),
                        "__call__",
                        Args::new([reason.get(), holder.clone()]),
                    )
                    .await?,
            )
            .await);
        }
        let scope_13 = call(
            world,
            "persistence.sqlite.admin._reconcile:_path_scan_lock",
            Args::new([path.clone()]),
        )
        .await?;
        enter(world, &scope_13).await?;
        let done_14 = block(async {
if call(world, "persistence.sqlite.admin._reconcile:schema_drift_reason", Args::new([path.clone()])).await?.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
let signature = call(world, "persistence.sqlite.admin._reconcile:_verify_clean_before_lock", Args::new([path.clone(), too_slow.clone()])).await?;
let mut done_15 = block(async {
let scope_16 = call(world, "persistence.sqlite.admin._reconcile:_reserve_for_ddl", Args::new([home.get(), path.clone(), owned.get()])).await?;
let entered_18 = enter(world, &scope_16).await?;
let done_17 = block(async {
let current = entered_18;
if world.is_true(&current).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let budget = call(world, "persistence.sqlite.admin._reconcile:_Budget", Args::new([world.look_up("persistence.sqlite.admin._reconcile:BROWSE_RECONCILE_BUDGET_S").await?])).await?;
if world.is_true(&{ holder = call(world, "persistence.sqlite.admin._reconcile:_lockless_gateway_holder", Args::new([path.clone()])).await?; holder.clone() }).await? {
return Err(raised(world, &world.call(&owned.get(), "__call__", Args::new([reason.get(), holder.clone()])).await?).await);
}
if !equal(world, &call(world, "persistence.sqlite.admin._reconcile:_store_signature", Args::new([path.clone()])).await?, &signature).await? {
return Err(raised(world, &call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_19 = String::new();
shown_19.push_str("Session store for profile '");
shown_19 += &shown(world, &label.get(), ' ', "").await?;
shown_19.push_str("' changed while browsing verified it (");
shown_19 += &shown(world, &reason.get(), ' ', "").await?;
shown_19.push_str("); nothing was changed. Retry in a moment; the list was not cleared.");
Val::from(shown_19) }])).await?).await);
}
let not_writable = world.closure("persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.not_writable", &[], reconcile_drift_for_browse_not_writable, vec![Param { name: "why", kind: "", default: None }], &[("label", &label), ("reason", &reason)]);
let mut each_20 = Each::of(world, &Val::tuple([path.clone(), world.get(&path, "parent").await?])).await?;
while let Some(thing_21) = each_20.next(world).await? {
let target = thing_21;
if !(world.is_true(&call(world, "os:access", Args::new([target.clone(), world.look_up("os:W_OK").await?])).await?).await?) {
return Err(raised(world, &world.call(&not_writable, "__call__", Args::new([call(world, "builtins:str", Args::new([target.clone()])).await?])).await?).await);
}
}
let mut done_22 = block(async {
call(world, "persistence.sqlite.admin._reconcile:_apply_additive_schema", Args::new([path.clone(), budget.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_23) = &done_22 {
let error_23 = error_23.clone();
if takes(world, &error_23, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_23.clone());
done_22 = block(async {
if contains(world, &world.call(&call(world, "builtins:str", Args::new([exc.clone()])).await?, "lower", Args::default()).await?, &text("readonly")).await? {
return Err(raised_from(world, &world.call(&not_writable, "__call__", Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?])).await?, &exc).await);
}
return Err(error_23.clone());
}).await;
} else if takes(world, &error_23, &world.look_up("persistence.sqlite.admin._reconcile:DeclarativeDrift").await?).await? {
exc = Val::from(error_23.clone());
done_22 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_24 = String::new();
shown_24.push_str("Session store for profile '");
shown_24 += &shown(world, &label.get(), ' ', "").await?;
shown_24.push_str("' is behind this Hermes version and could not be caught up (");
shown_24 += &shown(world, &exc, ' ', "").await?;
shown_24.push_str("); nothing was changed. Run `hermes sessions repair` for that profile.");
Val::from(shown_24) }])).await?, &exc).await);
}).await;
}
}
done_22?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_16, done_17).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
if let Err(error_25) = &done_15 {
let error_25 = error_25.clone();
if takes(world, &error_25, &world.look_up("persistence.sqlite.admin._reconcile:BrowseBudgetExceeded").await?).await? {
exc = Val::from(error_25.clone());
done_15 = block(async {
return Err(raised_from(world, &world.call(&too_slow, "__call__", Args::default()).await?, &exc).await);
}).await;
} else if takes(world, &error_25, &world.look_up("persistence.sqlite.admin._reconcile:_SiblingStillBusy").await?).await? {
exc = Val::from(error_25.clone());
done_15 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_26 = String::new();
shown_26.push_str("Session store for profile '");
shown_26 += &shown(world, &label.get(), ' ', "").await?;
shown_26.push_str("' is being brought up to date by another Hermes process (");
shown_26 += &shown(world, &exc, ' ', "").await?;
shown_26.push_str("). Retry in a moment; the list was not cleared.");
Val::from(shown_26) }])).await?, &exc).await);
}).await;
}
}
match done_15? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_13, done_14).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut after = Val::None;
        if world
            .is_true(&{
                after = call(
                    world,
                    "persistence.sqlite.admin._reconcile:schema_drift_reason",
                    Args::new([path.clone()]),
                )
                .await?;
                after.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._reconcile:DeclarativeDrift",
                    Args::new([{
                        let mut shown_27 = String::new();
                        shown_27.push_str("Session store for profile '");
                        shown_27 += &shown(world, &label.get(), ' ', "").await?;
                        shown_27.push_str(
                            "' is behind this Hermes version and could not be caught up (",
                        );
                        shown_27 += &shown(world, &after, ' ', "").await?;
                        shown_27.push_str("). Run `hermes sessions repair` for that profile.");
                        Val::from(shown_27)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&world.look_up("persistence.sqlite.admin._reconcile:logger").await?, "warning", Args::new([text("state.db at %s lagged SCHEMA_SQL (%s); added the missing tables/columns for browsing"), path.clone(), reason.get()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.owned`
fn reconcile_drift_for_browse_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let drift = locals.take("drift");
        let holder = locals.take("holder");
        let home = locals.shared("home");
        let label = locals.shared("label");
        let restart = if world.is_true(&holder).await? {
            text("hermes gateway restart")
        } else {
            call(
                world,
                "persistence.sqlite.admin._reconcile:_owning_gateway_restart",
                Args::new([home.get()]),
            )
            .await?
        };
        let who = if world.is_true(&holder).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" (");
                shown_1 += &shown(world, &holder, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        call(
            world,
            "persistence.sqlite.admin._reconcile:DeclarativeDrift",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("Session store for profile '");
                shown_2 += &shown(world, &label.get(), ' ', "").await?;
                shown_2.push_str("' is behind this Hermes version (");
                shown_2 += &shown(world, &drift, ' ', "").await?;
                shown_2.push_str("), and a running gateway owns it");
                shown_2 += &shown(world, &who, ' ', "").await?;
                shown_2.push_str(", so browsing will not write to it. Restart that gateway (`");
                shown_2 += &shown(world, &restart, ' ', "").await?;
                shown_2.push_str("`) to bring the store up to date.");
                Val::from(shown_2)
            }])
            .with("owned", Val::Bool(true)),
        )
        .await
    })
}

/// `persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.too_slow`
fn reconcile_drift_for_browse_too_slow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let label = locals.shared("label");
        let live_runtime_owner = locals.shared("live_runtime_owner");
        let owned = locals.shared("owned");
        let reason = locals.shared("reason");
        if !world
            .call(
                &live_runtime_owner.get(),
                "__call__",
                Args::new([home.get()]),
            )
            .await?
            .is_none()
        {
            return world
                .call(&owned.get(), "__call__", Args::new([reason.get()]))
                .await;
        }
        call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Session store for profile '");
shown_1 += &shown(world, &label.get(), ' ', "").await?;
shown_1.push_str("' is behind this Hermes version (");
shown_1 += &shown(world, &reason.get(), ' ', "").await?;
shown_1.push_str(") and is too large to verify and update within ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.admin._reconcile:BROWSE_RECONCILE_BUDGET_S").await?, ' ', ".0f").await?;
shown_1.push_str("s while browsing. Your history is untouched: nothing was changed and the list was not cleared. Run `");
shown_1 += &shown(world, &call(world, "persistence.sqlite.admin._reconcile:_repair_command", Args::new([home.get()])).await?, ' ', "").await?;
shown_1.push_str("` to bring it up to date (it has no time limit), then reload.");
Val::from(shown_1) }])).await
    })
}

/// `persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.not_writable`
fn reconcile_drift_for_browse_not_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let why = locals.take("why");
        let label = locals.shared("label");
        let reason = locals.shared("reason");
        call(world, "persistence.sqlite.admin._reconcile:DeclarativeDrift", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Session store for profile '");
shown_1 += &shown(world, &label.get(), ' ', "").await?;
shown_1.push_str("' is behind this Hermes version (");
shown_1 += &shown(world, &reason.get(), ' ', "").await?;
shown_1.push_str("), but ");
shown_1 += &shown(world, &why, ' ', "").await?;
shown_1.push_str(" is not writable by this user, so browsing cannot add the missing tables/columns; nothing was changed. Fix the permissions, then reload.");
Val::from(shown_1) }])).await
    })
}

/// `persistence.sqlite.admin._reconcile:repair_declarative_schema`
fn repair_declarative_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let backup = locals.take("backup");
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let exclusive_maintenance = world
            .look_up("gateway.runtime_ownership:exclusive_maintenance")
            .await?;
        let cross_process_repair_lock = world
            .look_up("persistence.sqlite._state.repair:_cross_process_repair_lock")
            .await?;
        let report = {
            let new_1 = NewDict::default();
            new_1.put(text("repaired"), Val::Bool(false));
            new_1.put(text("strategy"), Val::None);
            new_1.put(text("backup_path"), Val::None);
            new_1.put(text("error"), Val::None);
            new_1.done()
        };
        let mut done_2 = block(async {
            let scope_3 = world
                .call(
                    &exclusive_maintenance,
                    "__call__",
                    Args::new([list(vec![world.get(&path, "parent").await?])]),
                )
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let scope_5 = world
                    .call(
                        &cross_process_repair_lock,
                        "__call__",
                        Args::new([path.clone()]),
                    )
                    .await?;
                let entered_7 = enter(world, &scope_5).await?;
                let done_6 = block(async {
                    let holding = entered_7;
                    if !world.is_true(&holding).await? {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([text("could not obtain the state.db repair lock")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    call(
                        world,
                        "persistence.sqlite.admin._reconcile:_reconcile_locked",
                        Args::new([path.clone(), backup.clone(), report.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_5, done_6).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_2 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    ownershipconflict.clone(),
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:TimeoutError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_8.clone());
                done_2 = block(async {
                    put_item(
                        world,
                        &report,
                        &text("error"),
                        call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        Ok(report.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._reconcile:schema_drift_reason",
        schema_drift_reason
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_reconcile_snapshot",
        reconcile_snapshot
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_require_history_tables",
        require_history_tables
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_reconcile_locked",
        reconcile_locked
    ),
    code!(
        "persistence.sqlite.admin._reconcile:canonical_home",
        canonical_home
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_canonical_hermes_home",
        canonical_hermes_home
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_same_hermes_home",
        same_hermes_home
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_profile_label_for_home",
        profile_label_for_home
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_read_json_file",
        read_json_file
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_repair_command",
        repair_command
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_owner_remedy",
        owner_remedy
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_owning_gateway_restart",
        owning_gateway_restart
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_lockless_gateway_holder",
        lockless_gateway_holder
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.__init__",
        budget_init
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.remaining",
        budget_remaining
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.busy_timeout",
        budget_busy_timeout
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.arm",
        budget_arm
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.arm.<locals>.progress",
        budget_arm_progress
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_Budget.check",
        budget_check
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_apply_additive_schema",
        apply_additive_schema
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_LaggingStoreDamaged.__init__",
        lagging_store_damaged_init
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_integrity_problem",
        integrity_problem
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_store_signature",
        store_signature
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_path_scan_lock",
        path_scan_lock
    ),
    code!("persistence.sqlite.admin._reconcile:_reserving", reserving),
    code!(
        "persistence.sqlite.admin._reconcile:_reserve_for_ddl",
        reserve_for_ddl
    ),
    code!(
        "persistence.sqlite.admin._reconcile:_verify_clean_before_lock",
        verify_clean_before_lock
    ),
    code!(
        "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse",
        reconcile_drift_for_browse
    ),
    code!(
        "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.owned",
        reconcile_drift_for_browse_owned
    ),
    code!(
        "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.too_slow",
        reconcile_drift_for_browse_too_slow
    ),
    code!(
        "persistence.sqlite.admin._reconcile:reconcile_drift_for_browse.<locals>.not_writable",
        reconcile_drift_for_browse_not_writable
    ),
    code!(
        "persistence.sqlite.admin._reconcile:repair_declarative_schema",
        repair_declarative_schema
    ),
];
