//! `sqlite_support` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `sqlite_support:_mode_from_row`
fn mode_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(
            if world.is_true(&row).await? && (!item(world, &row, &Val::Int(0)).await?.is_none()) {
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `sqlite_support:_on_disk_journal_mode`
fn on_disk_journal_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut row = Val::None;
        let mut exc = Val::None;
        let mut last_exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(4)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let mut done_3 = block(async {
                row = world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA journal_mode")]))
                            .await?,
                        "fetchone",
                        Args::default(),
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
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        if !contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("disk i/o error"),
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::None));
                        }
                        last_exc = exc.clone();
                        call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
            let mut mode = if world.is_true(&row).await? {
                item(world, &row, &Val::Int(0)).await?
            } else {
                Val::None
            };
            if world
                .is_instance(&mode, &world.name("builtins:bytes")?)
                .await?
            {
                let mut done_5 = block(async {
                    mode = world
                        .call(&mode, "decode", Args::new([text("ascii")]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:UnicodeDecodeError")?).await? {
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
            }
            return Ok(if !mode.is_none() {
                world
                    .call(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([mode.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            });
        }
        world
            .call(
                &world.look_up("sqlite_support:logger").await?,
                "debug",
                Args::new([
                    text("_on_disk_journal_mode: retries exhausted on disk read (%s)"),
                    last_exc.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:_apply_wal_size_limit`
fn apply_wal_size_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA journal_size_limit=");
                        shown_2 += &shown(
                            world,
                            &world
                                .look_up("sqlite_support:_WAL_SIZE_LIMIT_BYTES")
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
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("sqlite_support:logger").await?,
                            "debug",
                            Args::new([text("journal_size_limit not applied: %s"), exc.clone()]),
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

/// `sqlite_support:_darwin_pragma`
fn darwin_pragma(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let pragma = locals.take("pragma");
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("sqlite3:OperationalError").await?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world
                    .call(&conn, "execute", Args::new([pragma.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:_apply_macos_checkpoint_barrier`
fn apply_macos_checkpoint_barrier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "sqlite_support:_darwin_pragma",
            Args::new([conn.clone(), text("PRAGMA checkpoint_fullfsync=1")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:_enforce_macos_synchronous_full`
fn enforce_macos_synchronous_full(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "sqlite_support:_darwin_pragma",
            Args::new([conn.clone(), text("PRAGMA synchronous=FULL")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:_apply_wal_companions`
fn apply_wal_companions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "sqlite_support:_apply_wal_size_limit",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "sqlite_support:_apply_macos_checkpoint_barrier",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "sqlite_support:_enforce_macos_synchronous_full",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:is_sqlite_wal_reset_vulnerable`
fn is_sqlite_wal_reset_vulnerable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version_info = locals.take("version_info");
        call(
            world,
            "sqlite_support:_is_sqlite_wal_reset_vulnerable",
            Args::new([if version_info.is_none() {
                world.look_up("sqlite3:sqlite_version_info").await?
            } else {
                version_info.clone()
            }]),
        )
        .await
    })
}

/// `sqlite_support:sqlite_source_id`
fn sqlite_source_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut row = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "contextlib:closing",
                Args::new([call(world, "sqlite3:connect", Args::new([text(":memory:")])).await?]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT sqlite_source_id()")]),
                            )
                            .await?,
                        "fetchone",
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
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world.is_true(&row).await? && (!item(world, &row, &Val::Int(0)).await?.is_none()) {
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                text("")
            },
        )
    })
}

/// `sqlite_support:_database_has_content`
fn database_has_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([text("PRAGMA page_count")]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return({
                let first_3 = call(world, "builtins:bool", Args::new([row.clone()])).await?;
                if world.is_true(&first_3).await? {
                    {
                        let first_2 = Val::Bool(!item(world, &row, &Val::Int(0)).await?.is_none());
                        if world.is_true(&first_2).await? {
                            Val::Bool(
                                ordered(
                                    world,
                                    &call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                                    &Val::Int(0),
                                    std::cmp::Ordering::is_gt,
                                )
                                .await?,
                            )
                        } else {
                            first_2
                        }
                    }
                } else {
                    first_3
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_1 {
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

/// `sqlite_support:resolve_journal_mode`
fn resolve_journal_mode(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            let databasesection = world
                .look_up("hermes_cli.config_schema:DatabaseSection")
                .await?;
            return Ok(Flow::Return(
                world
                    .get(
                        &world
                            .call(
                                &databasesection,
                                "from_config",
                                Args::new([world
                                    .call(&load_config_readonly, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                        "journal_mode",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("wal")));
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

/// `sqlite_support:routed_sessions_setting`
fn routed_sessions_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let env_var = locals.take("env_var");
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        if world
            .is_true(
                &world
                    .call(&get_hermes_home_override, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                let load_config_readonly = world
                    .look_up("hermes_cli.config:load_config_readonly")
                    .await?;
                return Ok(Flow::Return(
                    world
                        .call(
                            &{
                                let first_2 = world
                                    .call(
                                        &world
                                            .call(
                                                &load_config_readonly,
                                                "__call__",
                                                Args::default(),
                                            )
                                            .await?,
                                        "get",
                                        Args::new([text("sessions")]),
                                    )
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        call(world, "os:environ.get", Args::new([env_var.clone()])).await
    })
}

/// `sqlite_support:_journal_mode_explicitly_configured`
fn journal_mode_explicitly_configured(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut failedconfigread = Val::None;
        let mut raw = Val::None;
        let mut done_1 = block(async {
            let read_raw_config_readonly = world
                .look_up("hermes_cli.config:read_raw_config_readonly")
                .await?;
            failedconfigread = world
                .look_up("hermes_cli.config_read_errors:FailedConfigRead")
                .await?;
            raw = world
                .call(&read_raw_config_readonly, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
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
        if world.is_instance(&raw, &failedconfigread).await? {
            return Ok(Val::Bool(true));
        }
        let database = world
            .call(
                &{
                    let first_3 = raw.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("database")]),
            )
            .await?;
        Ok({
            let first_4 = Val::Bool(
                world
                    .is_instance(&database, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_4).await? {
                Val::Bool(
                    world
                        .is_instance(
                            &world
                                .call(&database, "get", Args::new([text("journal_mode")]))
                                .await?,
                            &world.name("builtins:str")?,
                        )
                        .await?,
                )
            } else {
                first_4
            }
        })
    })
}

/// `sqlite_support:_network_fs_new_store_mode`
fn network_fs_new_store_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_file = call(
            world,
            "sqlite_support:_connection_db_file",
            Args::new([conn.clone()]),
        )
        .await?;
        if !world.is_true(&db_file).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:_path_on_network_fs",
                        Args::new([db_file.clone()]),
                    )
                    .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:_journal_mode_explicitly_configured",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "sqlite_support:_log_once",
            Args::new([text("network_fs_new_store"), db_file.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `sqlite_support:_mountinfo_fstype`
fn mountinfo_fstype(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let mountinfo_path = locals.take("mountinfo_path");
        let mut lines = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([mountinfo_path.clone(), text("r")])
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                lines = world
                    .call(
                        &world.call(&fh, "read", Args::default()).await?,
                        "splitlines",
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
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let [part_6, part_7] = unpack(world, &Val::tuple([Val::Int(-1), text("")])).await?;
        let mut best_len = part_6;
        let mut best_fstype = part_7;
        let mut each_8 = Each::of(world, &lines).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let line = thing_9;
            let [part_10, part_11, part_12] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text(" - ")]))
                    .await?,
            )
            .await?;
            let fields = part_10;
            let _unused = part_11;
            let tail = part_12;
            let parts = world.call(&fields, "split", Args::default()).await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(5),
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || !world.is_true(&tail).await?
            {
                continue;
            }
            let mut mount_point = item(world, &parts, &Val::Int(4)).await?;
            if contains(world, &mount_point, &text("\\")).await? {
                mount_point = world
                    .call(
                        &world
                            .call(
                                &mount_point,
                                "encode",
                                Args::new([text("latin-1"), text("ignore")]),
                            )
                            .await?,
                        "decode",
                        Args::new([text("unicode_escape")]),
                    )
                    .await?;
            }
            if (equal(world, &directory, &mount_point).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &directory,
                                "startswith",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(&mount_point, "rstrip", Args::new([text("/")]))
                                        .await?,
                                    &text("/"),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([mount_point.clone()])).await?,
                    &best_len,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    let [part_13, part_14] = unpack(
                        world,
                        &Val::tuple([
                            call(world, "builtins:len", Args::new([mount_point.clone()])).await?,
                            item(
                                world,
                                &world.call(&tail, "split", Args::default()).await?,
                                &Val::Int(0),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    best_len = part_13;
                    best_fstype = part_14;
                }
            }
        }
        world.call(&best_fstype, "lower", Args::default()).await
    })
}

/// `sqlite_support:_detect_cross_vm_fs`
fn detect_cross_vm_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let mountinfo_path = locals.take("mountinfo_path");
        if !equal(world, &world.look_up("sys:platform").await?, &text("linux")).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world.look_up("sqlite_support:_CROSS_VM_FSTYPES").await?,
                &call(
                    world,
                    "sqlite_support:_mountinfo_fstype",
                    Args::new([directory.clone(), mountinfo_path.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `sqlite_support:path_on_cross_vm_fs`
fn path_on_cross_vm_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut directory = Val::None;
        let mut done_1 = block(async {
            directory = {
                let first_2 = call(
                    world,
                    "posixpath:dirname",
                    Args::new(
                        [call(world, "posixpath:realpath", Args::new([path.clone()])).await?],
                    ),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("/")
                }
            };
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
                    world.name("builtins:ValueError")?,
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
        let mut cached = Val::None;
        let scope_4 = world
            .look_up("sqlite_support:_cross_vm_fs_cache_lock")
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            cached = world
                .call(
                    &world.look_up("sqlite_support:_cross_vm_fs_cache").await?,
                    "get",
                    Args::new([directory.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        if cached.is_none() {
            cached = call(
                world,
                "sqlite_support:_detect_cross_vm_fs",
                Args::new([directory.clone()]),
            )
            .await?;
            let scope_6 = world
                .look_up("sqlite_support:_cross_vm_fs_cache_lock")
                .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                let new_8 = cached.clone();
                put_item(
                    world,
                    &world.look_up("sqlite_support:_cross_vm_fs_cache").await?,
                    &directory,
                    new_8,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_6, done_7).await?;
        }
        Ok(cached.clone())
    })
}

/// `sqlite_support:_detect_network_fs`
fn detect_network_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let mountinfo_path = locals.take("mountinfo_path");
        if !equal(world, &world.look_up("sys:platform").await?, &text("linux")).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world.look_up("sqlite_support:_NETWORK_FS_FSTYPES").await?,
                &call(
                    world,
                    "sqlite_support:_mountinfo_fstype",
                    Args::new([directory.clone(), mountinfo_path.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `sqlite_support:_path_on_network_fs`
fn path_on_network_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut directory = Val::None;
        let mut done_1 = block(async {
            directory = {
                let first_2 = call(
                    world,
                    "posixpath:dirname",
                    Args::new(
                        [call(world, "posixpath:realpath", Args::new([path.clone()])).await?],
                    ),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("/")
                }
            };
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
                    world.name("builtins:ValueError")?,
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
        let mut cached = Val::None;
        let scope_4 = world
            .look_up("sqlite_support:_network_fs_cache_lock")
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            cached = world
                .call(
                    &world.look_up("sqlite_support:_network_fs_cache").await?,
                    "get",
                    Args::new([directory.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        if cached.is_none() {
            cached = call(
                world,
                "sqlite_support:_detect_network_fs",
                Args::new([directory.clone()]),
            )
            .await?;
            let scope_6 = world
                .look_up("sqlite_support:_network_fs_cache_lock")
                .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                let new_8 = cached.clone();
                put_item(
                    world,
                    &world.look_up("sqlite_support:_network_fs_cache").await?,
                    &directory,
                    new_8,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_6, done_7).await?;
        }
        Ok(cached.clone())
    })
}

/// `sqlite_support:_connection_db_file`
fn connection_db_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([text("PRAGMA database_list")]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(
                if world.is_true(&row).await?
                    && world
                        .is_true(&item(world, &row, &Val::Int(2)).await?)
                        .await?
                {
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(2)).await?]),
                    )
                    .await?
                } else {
                    text("")
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("sqlite3:OperationalError").await?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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

/// `sqlite_support:_verify_configured_delete`
fn verify_configured_delete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actual = locals.take("actual");
        if !equal(world, &actual, &text("delete")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "sqlite3:OperationalError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("could not set configured journal_mode=delete (got ");
                        shown_1 += &shown(
                            world,
                            &{
                                let first_2 = actual.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("no result")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(actual.clone())
    })
}

/// `sqlite_support:apply_wal_with_fallback`
fn apply_wal_with_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_label = locals.take("db_label");
        let require_wal = locals.take("require_wal");
        let mut config_module = call(
            world,
            "sys:modules.get",
            Args::new([text("hermes_cli.config")]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([config_module.clone(), text("__spec__"), Val::None]),
                        )
                        .await?,
                        text("_initializing"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            config_module = Val::None;
        }
        let config_lock = call(
            world,
            "builtins:getattr",
            Args::new([config_module.clone(), text("_CONFIG_LOCK"), Val::None]),
        )
        .await?;
        let acquired = {
            let first_1 = Val::Bool(!config_lock.is_none());
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &config_lock,
                        "acquire",
                        Args::default().with("blocking", Val::Bool(false)),
                    )
                    .await?
            } else {
                first_1
            }
        };
        let mut current_mode = Val::None;
        let mut configured = Val::None;
        let done_2 = block(async {
            if !config_lock.is_none() && !world.is_true(&acquired).await? {
                current_mode = call(
                    world,
                    "sqlite_support:_on_disk_journal_mode",
                    Args::new([conn.clone()]),
                )
                .await?;
                if equal(world, &current_mode, &text("wal")).await? {
                    if world
                        .is_true(
                            &call(
                                world,
                                "sqlite_support:is_sqlite_wal_reset_vulnerable",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "sqlite_support:_apply_delete_for_wal_reset_bug",
                                Args::new([conn.clone()]).with("db_label", db_label.clone()),
                            )
                            .await?,
                        ));
                    }
                    call(
                        world,
                        "sqlite_support:_apply_wal_companions",
                        Args::new([conn.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(text("wal")));
                }
                if (equal(world, &current_mode, &text("delete")).await?)
                    && !world.is_true(&require_wal).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "sqlite_support:_database_has_content",
                                Args::new([conn.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    if world
                        .is_true(
                            &call(
                                world,
                                "sqlite_support:is_sqlite_wal_reset_vulnerable",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "sqlite_support:_log_wal_reset_bug_once",
                            Args::new([db_label.clone()]).with("kept_wal", Val::Bool(false)),
                        )
                        .await?;
                    }
                    return Ok(Flow::Return(text("delete")));
                }
            }
            configured = call(
                world,
                "sqlite_support:resolve_journal_mode",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if world.is_true(&acquired).await? {
                world.call(&config_lock, "release", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "sqlite_support:is_sqlite_wal_reset_vulnerable",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "sqlite_support:_apply_delete_for_wal_reset_bug",
                Args::new([conn.clone()])
                    .with("db_label", db_label.clone())
                    .with(
                        "require_delete",
                        Val::Bool(equal(world, &configured, &text("delete")).await?),
                    ),
            )
            .await;
        }
        current_mode = call(
            world,
            "sqlite_support:_on_disk_journal_mode",
            Args::new([conn.clone()]),
        )
        .await?;
        if equal(world, &current_mode, &text("wal")).await? {
            if equal(world, &configured, &text("delete")).await? {
                call(
                    world,
                    "sqlite_support:_log_configured_delete_overridden_once",
                    Args::new([db_label.clone()]),
                )
                .await?;
            }
            call(
                world,
                "sqlite_support:_warn_existing_wal_on_cross_vm_fs",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "sqlite_support:_warn_existing_wal_on_network_fs",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "sqlite_support:_apply_wal_companions",
                Args::new([conn.clone()]),
            )
            .await?;
            return Ok(text("wal"));
        }
        if equal(world, &configured, &text("delete")).await? {
            if current_mode.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:OperationalError",
                        Args::new([world
                            .look_up("sqlite_support:_CANNOT_VERIFY_DELETE_MSG")
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "sqlite_support:_verify_configured_delete",
                Args::new([call(
                    world,
                    "sqlite_support:_set_journal_mode_no_wait",
                    Args::new([conn.clone(), text("DELETE")]),
                )
                .await?]),
            )
            .await;
        }
        if current_mode.is_none() {
            if world.is_true(&require_wal).await? {
                return Err(raised(world, &call(world, "sqlite_support:WalUnsupportedError", Args::new([text("could not verify the on-disk journal mode (database is locked — possible concurrent openers); cannot guarantee WAL")])).await?).await);
            }
            call(
                world,
                "sqlite_support:_log_once",
                Args::new([text("wal_probe_unknown"), db_label.clone()]),
            )
            .await?;
            return Ok(text("wal"));
        }
        let db_file = call(
            world,
            "sqlite_support:_connection_db_file",
            Args::new([conn.clone()]),
        )
        .await?;
        if world.is_true(&db_file).await?
            && world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:path_on_cross_vm_fs",
                        Args::new([db_file.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            if world.is_true(&require_wal).await? {
                return Err(raised(world, &call(world, "sqlite_support:WalUnsupportedError", Args::new([text("journal_mode=WAL refused: database is on a cross-VM filesystem (virtiofs/9p) where WAL shared-memory silently corrupts")])).await?).await);
            }
            call(
                world,
                "sqlite_support:_log_once",
                Args::new([text("cross_vm_fs"), db_label.clone()]),
            )
            .await?;
            return Ok({
                let first_4 = call(
                    world,
                    "sqlite_support:_set_journal_mode_no_wait",
                    Args::new([conn.clone(), text("DELETE")]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("delete")
                }
            });
        }
        if !world.is_true(&require_wal).await?
            && world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:_network_fs_new_store_mode",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok({
                let first_5 = current_mode.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("delete")
                }
            });
        }
        call(
            world,
            "sqlite_support:_enable_wal",
            Args::new([
                conn.clone(),
                db_label.clone(),
                require_wal.clone(),
                current_mode.clone(),
            ]),
        )
        .await
    })
}

/// `sqlite_support:_enable_wal`
fn enable_wal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let db_label = locals.shared("db_label");
        let require_wal = locals.take("require_wal");
        let current_mode = locals.shared("current_mode");
        let upgrading_existing_db = Shared::of({
            let first_2 = Val::Bool(!current_mode.get().is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 =
                        Val::Bool(!equal(world, &current_mode.get(), &text("wal")).await?);
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "sqlite_support:_database_has_content",
                            Args::new([conn.get()]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        });
        let wal_activated = world.closure(
            "sqlite_support:_enable_wal.<locals>._wal_activated",
            &[],
            enable_wal_wal_activated,
            vec![],
            &[
                ("conn", &conn),
                ("current_mode", &current_mode),
                ("db_label", &db_label),
                ("upgrading_existing_db", &upgrading_existing_db),
            ],
        );
        let mut done_3 = block(async {
            let mode = call(
                world,
                "sqlite_support:_mode_from_row",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &conn.get(),
                                "execute",
                                Args::new([text("PRAGMA journal_mode=WAL")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            if equal(world, &mode, &text("wal")).await? {
                return Ok(Flow::Return(
                    world
                        .call(&wal_activated, "__call__", Args::default())
                        .await?,
                ));
            }
            let silent_exc = call(
                world,
                "sqlite_support:WalUnsupportedError",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("journal_mode=WAL refused without raising (still ");
                    shown_4 += &shown(world, &mode, 'r', "").await?;
                    shown_4.push_str(")");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            if world.is_true(&require_wal).await? {
                return Err(raised(world, &silent_exc).await);
            }
            call(
                world,
                "sqlite_support:_log_wal_fallback_once",
                Args::new([db_label.get(), silent_exc.clone()]),
            )
            .await?;
            return Ok(Flow::Return({
                let first_5 = mode.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("delete")
                }
            }));
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world.look_up("sqlite_support:WalUnsupportedError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Err(error_6.clone());
                })
                .await;
            } else if takes(
                world,
                &error_6,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let mut exc = Val::from(error_6.clone());
                done_3 = block(async {
                    let msg = world
                        .call(
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?;
                    if !({
                        let mut found_7 = false;
                        let mut each_9 = Each::of(
                            world,
                            &world
                                .look_up("sqlite_support:_WAL_INCOMPAT_MARKERS")
                                .await?,
                        )
                        .await?;
                        'search_8: while let Some(thing_10) = each_9.next(world).await? {
                            let marker = thing_10;
                            if contains(world, &msg, &marker).await? {
                                found_7 = true;
                                break 'search_8;
                            }
                        }
                        found_7
                    }) {
                        return Err(error_6.clone());
                    }
                    if contains(world, &msg, &text("disk i/o error")).await? {
                        let mut row = Val::None;
                        let mut retry_exc = Val::None;
                        let mut each_11 = Each::of(
                            world,
                            &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
                        )
                        .await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let _unused = thing_12;
                            call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
                            let mut done_13 = block(async {
                                row = world
                                    .call(
                                        &world
                                            .call(
                                                &conn.get(),
                                                "execute",
                                                Args::new([text("PRAGMA journal_mode=WAL")]),
                                            )
                                            .await?,
                                        "fetchone",
                                        Args::default(),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_14) = &done_13 {
                                let error_14 = error_14.clone();
                                if takes(
                                    world,
                                    &error_14,
                                    &world.look_up("sqlite3:OperationalError").await?,
                                )
                                .await?
                                {
                                    retry_exc = Val::from(error_14.clone());
                                    done_13 = block(async {
                                        if !contains(
                                            world,
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([retry_exc.clone()]),
                                                    )
                                                    .await?,
                                                    "lower",
                                                    Args::default(),
                                                )
                                                .await?,
                                            &text("disk i/o error"),
                                        )
                                        .await?
                                        {
                                            return Err(error_14.clone());
                                        }
                                        exc = retry_exc.clone();
                                        return Ok(Flow::Continue);
                                    })
                                    .await;
                                }
                            }
                            match done_13? {
                                Flow::Continue => continue,
                                Flow::Next | Flow::Return(_) | Flow::Break => {}
                            }
                            if equal(
                                world,
                                &call(
                                    world,
                                    "sqlite_support:_mode_from_row",
                                    Args::new([row.clone()]),
                                )
                                .await?,
                                &text("wal"),
                            )
                            .await?
                            {
                                return Ok(Flow::Return(
                                    world
                                        .call(&wal_activated, "__call__", Args::default())
                                        .await?,
                                ));
                            }
                            break;
                        }
                    }
                    if contains(
                        world,
                        &Val::tuple([text("wal"), Val::None]),
                        &call(
                            world,
                            "sqlite_support:_on_disk_journal_mode",
                            Args::new([conn.get()]),
                        )
                        .await?,
                    )
                    .await?
                    {
                        return Err(error_6.clone());
                    }
                    if world.is_true(&require_wal).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "sqlite_support:WalUnsupportedError",
                                Args::new([
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    call(
                        world,
                        "sqlite_support:_log_wal_fallback_once",
                        Args::new([db_label.get(), exc.clone()]),
                    )
                    .await?;
                    let mut done_15 = block(async {
                        call(
                            world,
                            "sqlite_support:_set_journal_mode_no_wait",
                            Args::new([conn.get(), text("DELETE")]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_16) = &done_15 {
                        let error_16 = error_16.clone();
                        if takes(
                            world,
                            &error_16,
                            &world.look_up("sqlite3:OperationalError").await?,
                        )
                        .await?
                        {
                            let delete_exc = Val::from(error_16.clone());
                            done_15 = block(async {
                                call(
                                    world,
                                    "sqlite_support:_log_once",
                                    Args::new([
                                        text("wal_delete_fallback_failed"),
                                        db_label.get(),
                                        exc.clone(),
                                        delete_exc.clone(),
                                    ]),
                                )
                                .await?;
                                let mut read_back = Val::None;
                                let mut done_17 = block(async {
                                    read_back = call(
                                        world,
                                        "sqlite_support:_mode_from_row",
                                        Args::new([world
                                            .call(
                                                &world
                                                    .call(
                                                        &conn.get(),
                                                        "execute",
                                                        Args::new([text("PRAGMA journal_mode")]),
                                                    )
                                                    .await?,
                                                "fetchone",
                                                Args::default(),
                                            )
                                            .await?]),
                                    )
                                    .await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                if let Err(error_18) = &done_17 {
                                    let error_18 = error_18.clone();
                                    if takes(
                                        world,
                                        &error_18,
                                        &world.look_up("sqlite3:OperationalError").await?,
                                    )
                                    .await?
                                    {
                                        done_17 = block(async {
                                            read_back = text("");
                                            Ok(Flow::Next)
                                        })
                                        .await;
                                    }
                                }
                                done_17?;
                                return Ok(Flow::Return({
                                    let first_19 = read_back.clone();
                                    if world.is_true(&first_19).await? {
                                        first_19
                                    } else {
                                        text("delete")
                                    }
                                }));
                            })
                            .await;
                        }
                    }
                    match done_15? {
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Next | Flow::Break | Flow::Continue => {}
                    }
                    return Ok(Flow::Return(text("delete")));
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

/// `sqlite_support:_enable_wal.<locals>._wal_activated`
fn enable_wal_wal_activated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let current_mode = locals.shared("current_mode");
        let db_label = locals.shared("db_label");
        let upgrading_existing_db = locals.shared("upgrading_existing_db");
        if world.is_true(&upgrading_existing_db.get()).await? {
            call(
                world,
                "sqlite_support:_log_journal_mode_upgrade_once",
                Args::new([db_label.get(), current_mode.get()]),
            )
            .await?;
        }
        call(
            world,
            "sqlite_support:_apply_wal_companions",
            Args::new([conn.get()]),
        )
        .await?;
        Ok(text("wal"))
    })
}

/// `sqlite_support:_set_journal_mode_no_wait`
fn set_journal_mode_no_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mode = locals.take("mode");
        let mut previous_timeout = Val::None;
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([text("PRAGMA busy_timeout")]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            previous_timeout = if world.is_true(&row).await?
                && (!item(world, &row, &Val::Int(0)).await?.is_none())
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::Int(0)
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
                    world.look_up("sqlite3:OperationalError").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    previous_timeout = Val::Int(0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        world
            .call(&conn, "execute", Args::new([text("PRAGMA busy_timeout=0")]))
            .await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "sqlite_support:_mode_from_row",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_4 = String::new();
                                        shown_4.push_str("PRAGMA journal_mode=");
                                        shown_4 += &shown(world, &mode, ' ', "").await?;
                                        Val::from(shown_4)
                                    }]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        block(async {
            let scope_6 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("sqlite3:OperationalError").await?]),
            )
            .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("PRAGMA busy_timeout=");
                            shown_8 += &shown(world, &previous_timeout, ' ', "").await?;
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_6, done_7).await?;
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

/// `sqlite_support:_warn_existing_wal_on_cross_vm_fs`
fn warn_existing_wal_on_cross_vm_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_file = call(
            world,
            "sqlite_support:_connection_db_file",
            Args::new([conn.clone()]),
        )
        .await?;
        if world.is_true(&db_file).await?
            && world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:path_on_cross_vm_fs",
                        Args::new([db_file.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "sqlite_support:_log_once",
                Args::new([text("cross_vm_fs_existing_wal"), db_file.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:_warn_existing_wal_on_network_fs`
fn warn_existing_wal_on_network_fs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_file = call(
            world,
            "sqlite_support:_connection_db_file",
            Args::new([conn.clone()]),
        )
        .await?;
        if world.is_true(&db_file).await?
            && world
                .is_true(
                    &call(
                        world,
                        "sqlite_support:_path_on_network_fs",
                        Args::new([db_file.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "sqlite_support:_log_once",
                Args::new([text("network_fs_existing_wal"), db_file.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:_apply_delete_for_wal_reset_bug`
fn apply_delete_for_wal_reset_bug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_label = locals.take("db_label");
        let require_delete = locals.take("require_delete");
        let current = call(
            world,
            "sqlite_support:_on_disk_journal_mode",
            Args::new([conn.clone()]),
        )
        .await?;
        if equal(world, &current, &text("wal")).await? {
            call(
                world,
                "sqlite_support:_log_wal_reset_bug_once",
                Args::new([db_label.clone()]).with("kept_wal", Val::Bool(true)),
            )
            .await?;
            if world.is_true(&require_delete).await? {
                call(
                    world,
                    "sqlite_support:_log_configured_delete_overridden_once",
                    Args::new([db_label.clone()]),
                )
                .await?;
            }
            call(
                world,
                "sqlite_support:_warn_existing_wal_on_cross_vm_fs",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "sqlite_support:_warn_existing_wal_on_network_fs",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "sqlite_support:_apply_wal_companions",
                Args::new([conn.clone()]),
            )
            .await?;
            return Ok(text("wal"));
        }
        if current.is_none() {
            if world.is_true(&require_delete).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:OperationalError",
                        Args::new([world
                            .look_up("sqlite_support:_CANNOT_VERIFY_DELETE_MSG")
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "sqlite_support:_log_wal_reset_bug_once",
                Args::new([db_label.clone()])
                    .with("kept_wal", Val::Bool(true))
                    .with("indeterminate", Val::Bool(true)),
            )
            .await?;
            return Ok(text("wal"));
        }
        let mut actual = text("");
        let mut done_1 = block(async {
            actual = call(
                world,
                "sqlite_support:_set_journal_mode_no_wait",
                Args::new([conn.clone(), text("DELETE")]),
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
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&require_delete).await? {
                        return Err(error_2.clone());
                    }
                    if world
                        .is_true(
                            &call(
                                world,
                                "sqlite_support:is_sqlite_lock_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "sqlite_support:_log_wal_reset_bug_once",
                            Args::new([db_label.clone()])
                                .with("kept_wal", Val::Bool(true))
                                .with("indeterminate", Val::Bool(true)),
                        )
                        .await?;
                        return Ok(Flow::Return({
                            let first_3 = current.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("delete")
                            }
                        }));
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&require_delete).await? {
            call(
                world,
                "sqlite_support:_verify_configured_delete",
                Args::new([actual.clone()]),
            )
            .await?;
        }
        call(
            world,
            "sqlite_support:_log_wal_reset_bug_once",
            Args::new([db_label.clone()]).with("kept_wal", Val::Bool(false)),
        )
        .await?;
        Ok(text("delete"))
    })
}

/// `sqlite_support:wal_reset_repair_hint`
fn wal_reset_repair_hint(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let detect_install_method = world
                .look_up("hermes_cli.config:detect_install_method")
                .await?;
            let get_project_root = world.look_up("hermes_cli.config:get_project_root").await?;
            let recommended_update_command_for_method = world
                .look_up("hermes_cli.config:recommended_update_command_for_method")
                .await?;
            let method = world
                .call(
                    &detect_install_method,
                    "__call__",
                    Args::new([world
                        .call(&get_project_root, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            let cmd = world
                .call(
                    &recommended_update_command_for_method,
                    "__call__",
                    Args::new([method.clone()]),
                )
                .await?;
            if contains(
                world,
                &set(world, vec![text("git"), text("unknown")]).await?,
                &method,
            )
            .await?
            {
                return Ok(Flow::Return({
                    let mut shown_2 = String::new();
                    shown_2
                        .push_str("Hermes-managed installs can repair the embedded runtime with `");
                    shown_2 += &shown(world, &cmd, ' ', "").await?;
                    shown_2.push_str("`");
                    Val::from(shown_2)
                }));
            }
            return Ok(Flow::Return(
                if equal(world, &method, &text("docker")).await? {
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("update the container image with `");
                        shown_3 += &shown(world, &cmd, ' ', "").await?;
                        shown_3.push_str("`");
                        Val::from(shown_3)
                    }
                } else {
                    cmd.clone()
                },
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
return Ok(Flow::Return(text("install a Python build bundled with SQLite 3.51.3+ (or backports 3.50.7 / 3.44.6) and restart Hermes")));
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

/// `sqlite_support:_log_once`
fn log_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let db_label = locals.take("db_label");
        let args_ = locals.take("args");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &item(
                world,
                &world.look_up("sqlite_support:_ONCE_LOGS").await?,
                &kind,
            )
            .await?,
        )
        .await?;
        let lock = part_1;
        let set_name = part_2;
        let level = part_3;
        let message = part_4;
        let seen = item(
            world,
            &world
                .get(&world.name("sqlite_support")?, "__dict__")
                .await?,
            &set_name,
        )
        .await?;
        let scope_5 = lock.clone();
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            if contains(world, &seen, &db_label).await? {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(&seen, "add", Args::new([db_label.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.look_up("sqlite_support:logger").await?,
                "log",
                Args::new([level.clone(), message.clone(), db_label.clone()])
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &args_).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let a = thing_9;
                                    all_7.push(
                                        if world
                                            .is_true(
                                                &call(
                                                    world,
                                                    "builtins:callable",
                                                    Args::new([a.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?
                                        {
                                            world.call(&a, "__call__", Args::default()).await?
                                        } else {
                                            a.clone()
                                        },
                                    );
                                }
                                all_7
                            }))
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:_log_wal_reset_bug_once`
fn log_wal_reset_bug_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_label = locals.take("db_label");
        let kept_wal = locals.take("kept_wal");
        let indeterminate = locals.take("indeterminate");
        let action = item(
            world,
            &world
                .look_up("sqlite_support:_WAL_RESET_BUG_ACTIONS")
                .await?,
            &if world.is_true(&indeterminate).await? {
                text("indeterminate")
            } else {
                if world.is_true(&kept_wal).await? {
                    text("kept_wal")
                } else {
                    text("delete")
                }
            },
        )
        .await?;
        call(
            world,
            "sqlite_support:_log_once",
            Args::new([
                text("wal_reset_bug"),
                db_label.clone(),
                world.look_up("sqlite3:sqlite_version").await?,
                world.look_up("sys:executable").await?,
                action.clone(),
                world
                    .look_up("sqlite_support:wal_reset_repair_hint")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:_log_journal_mode_upgrade_once`
fn log_journal_mode_upgrade_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_label = locals.take("db_label");
        let previous_mode = locals.take("previous_mode");
        call(
            world,
            "sqlite_support:_log_once",
            Args::new([
                text("journal_upgrade"),
                db_label.clone(),
                previous_mode.clone(),
                previous_mode.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:resolve_synchronous_level`
fn resolve_synchronous_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_value = locals.take("raw_value");
        if world
            .is_instance(&raw_value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(if matches!(raw_value.clone(), Val::Bool(false)) {
                Val::Int(0)
            } else {
                Val::None
            });
        }
        if world
            .is_instance(&raw_value, &world.name("builtins:int")?)
            .await?
        {
            return Ok(
                if contains(
                    world,
                    &world.look_up("sqlite_support:_SYNCHRONOUS_NAMES").await?,
                    &raw_value,
                )
                .await?
                {
                    raw_value.clone()
                } else {
                    Val::None
                },
            );
        }
        let text_ = world
            .call(
                &call(world, "builtins:str", Args::new([raw_value.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world.look_up("sqlite_support:_SYNCHRONOUS_LEVELS").await?,
            &world.call(&text_, "upper", Args::default()).await?,
        )
        .await?
        {
            return item(
                world,
                &world.look_up("sqlite_support:_SYNCHRONOUS_LEVELS").await?,
                &world.call(&text_, "upper", Args::default()).await?,
            )
            .await;
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:TypeError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                if contains(
                    world,
                    &world.look_up("sqlite_support:_SYNCHRONOUS_NAMES").await?,
                    &call(world, "builtins:int", Args::new([text_.clone()])).await?,
                )
                .await?
                {
                    call(world, "builtins:int", Args::new([text_.clone()])).await?
                } else {
                    Val::None
                },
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

/// `sqlite_support:_apply_synchronous_pragma`
fn apply_synchronous_pragma(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let raw_value = locals.take("raw_value");
        let db_label = locals.take("db_label");
        let mut level = Val::None;
        if {
            level = call(
                world,
                "sqlite_support:resolve_synchronous_level",
                Args::new([raw_value.clone()]),
            )
            .await?;
            level.clone()
        }
        .is_none()
        {
            world.call(&world.look_up("sqlite_support:logger").await?, "warning", Args::new([text("%s: ignoring unrecognized database.synchronous=%r (expected OFF, NORMAL, FULL, EXTRA, or 0-3)"), db_label.clone(), raw_value.clone()])).await?;
            return Ok(Val::None);
        }
        if (equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?)
            && (ordered(
                world,
                &level,
                &world.look_up("sqlite_support:_SYNCHRONOUS_FULL").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            world.call(&world.look_up("sqlite_support:logger").await?, "warning", Args::new([text("%s: refusing database.synchronous=%s on macOS; keeping FULL. Darwin's fsync() does not guarantee write ordering, so a lower level readmits the half-written btree pages FULL exists to prevent."), db_label.clone(), item(world, &world.look_up("sqlite_support:_SYNCHRONOUS_NAMES").await?, &level).await?])).await?;
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.look_up("sqlite3:OperationalError").await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("PRAGMA synchronous=");
                        shown_3 += &shown(world, &level, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `sqlite_support:apply_database_pragmas`
fn apply_database_pragmas(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_label = locals.take("db_label");
        let mut cfg_get = Val::None;
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            cfg = world
                .call(&load_config_readonly, "__call__", Args::default())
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
        let mut raw_value = Val::None;
        let mut value = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                text("cache_size"),
                text("mmap_size"),
                text("temp_store"),
                text("wal_autocheckpoint"),
                text("journal_size_limit"),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let pragma_name = thing_4;
            if {
                raw_value = world
                    .call(
                        &cfg_get,
                        "__call__",
                        Args::new([cfg.clone(), text("database"), pragma_name.clone()])
                            .with("default", Val::None),
                    )
                    .await?;
                raw_value.clone()
            }
            .is_none()
            {
                continue;
            }
            let mut done_5 = block(async {
                value = call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([raw_value.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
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
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("sqlite_support:logger").await?,
                                "warning",
                                Args::new([
                                    text("%s: ignoring non-integer database.%s=%r"),
                                    db_label.clone(),
                                    pragma_name.clone(),
                                    raw_value.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let scope_7 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("sqlite3:OperationalError").await?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("PRAGMA ");
                            shown_9 += &shown(world, &pragma_name, ' ', "").await?;
                            shown_9.push_str("=");
                            shown_9 += &shown(world, &value, ' ', "").await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_7, done_8).await?;
        }
        let mut raw_synchronous = Val::None;
        if !{
            raw_synchronous = world
                .call(
                    &cfg_get,
                    "__call__",
                    Args::new([cfg.clone(), text("database"), text("synchronous")])
                        .with("default", Val::None),
                )
                .await?;
            raw_synchronous.clone()
        }
        .is_none()
        {
            call(
                world,
                "sqlite_support:_apply_synchronous_pragma",
                Args::new([conn.clone(), raw_synchronous.clone()])
                    .with("db_label", db_label.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:_version_tuple`
fn version_tuple(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let values = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &parts).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let part = thing_3;
                all_1.push(call(world, "builtins:int", Args::new([part.clone()])).await?);
            }
            all_1
        });
        world
            .call(
                &values,
                "extend",
                Args::new([op(
                    world,
                    Op::Mul,
                    &list(vec![Val::Int(0)]),
                    &op(
                        world,
                        Op::Sub,
                        &Val::Int(3),
                        &call(world, "builtins:len", Args::new([values.clone()])).await?,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        Ok(Val::tuple([
            item(world, &values, &Val::Int(0)).await?,
            item(world, &values, &Val::Int(1)).await?,
            item(world, &values, &Val::Int(2)).await?,
        ]))
    })
}

/// `sqlite_support:_is_sqlite_wal_reset_vulnerable`
fn is_sqlite_wal_reset_vulnerable_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version_info = locals.take("version_info");
        let info = call(
            world,
            "sqlite_support:_version_tuple",
            Args::new([version_info.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            !((ordered(
                world,
                &info,
                &Val::tuple([Val::Int(3), Val::Int(7), Val::Int(0)]),
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || (ordered(
                    world,
                    &info,
                    &Val::tuple([Val::Int(3), Val::Int(51), Val::Int(3)]),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                || ('compare: {
                    let side_3 = Val::tuple([Val::Int(3), Val::Int(50), Val::Int(7)]);
                    let side_1 = info.clone();
                    if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_2 = Val::tuple([Val::Int(3), Val::Int(51), Val::Int(0)]);
                    if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                })
                || ('compare: {
                    let side_6 = Val::tuple([Val::Int(3), Val::Int(44), Val::Int(6)]);
                    let side_4 = info.clone();
                    if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_5 = Val::tuple([Val::Int(3), Val::Int(45), Val::Int(0)]);
                    if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                })),
        ))
    })
}

/// `sqlite_support:open_db`
fn open_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let db_label = locals.take("db_label");
        let busy_timeout_ms = locals.take("busy_timeout_ms");
        let wal = locals.take("wal");
        let foreign_keys = locals.take("foreign_keys");
        let synchronous_full = locals.take("synchronous_full");
        let row_factory = locals.take("row_factory");
        let check_same_thread = locals.take("check_same_thread");
        let wal_lock_retries = locals.take("wal_lock_retries");
        let initialize = locals.take("initialize");
        path = call(world, "sqlite_support:Path", Args::new([path.clone()])).await?;
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let conn = call(
            world,
            "sqlite3:connect",
            Args::new([path.clone()])
                .with(
                    "timeout",
                    op(world, Op::Div, &busy_timeout_ms, &Val::Int(1000)).await?,
                )
                .with("check_same_thread", check_same_thread.clone()),
        )
        .await?;
        let mut done_1 = block(async {
            world.set(&conn, "row_factory", row_factory.clone()).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA busy_timeout=");
                        shown_2 += &shown(
                            world,
                            &call(world, "builtins:int", Args::new([busy_timeout_ms.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            if world.is_true(&wal).await? {
                let mut exc = Val::None;
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([wal_lock_retries.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let attempt = thing_4;
                    let mut done_5 = block(async {
                        call(
                            world,
                            "sqlite_support:apply_wal_with_fallback",
                            Args::new([conn.clone()]).with("db_label", db_label.clone()),
                        )
                        .await?;
                        return Ok(Flow::Break);
                    })
                    .await;
                    if let Err(error_6) = &done_5 {
                        let error_6 = error_6.clone();
                        if takes(
                            world,
                            &error_6,
                            &world.look_up("sqlite3:OperationalError").await?,
                        )
                        .await?
                        {
                            exc = Val::from(error_6.clone());
                            done_5 = block(async {
                                if (!equal(
                                    world,
                                    &world
                                        .call(
                                            &call(world, "builtins:str", Args::new([exc.clone()]))
                                                .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    &text("database is locked"),
                                )
                                .await?)
                                    || (equal(
                                        world,
                                        &op(world, Op::Add, &attempt, &Val::Int(1)).await?,
                                        &wal_lock_retries,
                                    )
                                    .await?)
                                {
                                    return Err(error_6.clone());
                                }
                                call(
                                    world,
                                    "time:sleep",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &Val::Float(0.01),
                                        &op(world, Op::Pow, &Val::Int(2), &attempt).await?,
                                    )
                                    .await?]),
                                )
                                .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_5? {
                        Flow::Break => break,
                        Flow::Next | Flow::Return(_) | Flow::Continue => {}
                    }
                }
            }
            if world.is_true(&foreign_keys).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA foreign_keys=ON")]),
                    )
                    .await?;
            }
            if world.is_true(&synchronous_full).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA synchronous=FULL")]),
                    )
                    .await?;
            }
            if !initialize.is_none() {
                world
                    .call(&initialize, "__call__", Args::new([conn.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world.call(&conn, "close", Args::default()).await?;
                    return Err(error_7.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(conn.clone())
    })
}

/// `sqlite_support:add_column_if_missing`
fn add_column_if_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let ddl = locals.take("ddl");
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("ALTER TABLE ");
                        shown_2 += &shown(world, &table, ' ', "").await?;
                        shown_2.push_str(" ADD COLUMN ");
                        shown_2 += &shown(world, &ddl, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    if contains(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("duplicate column name"),
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    return Err(error_3.clone());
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

/// `sqlite_support:read_only_db_uri`
fn read_only_db_uri(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .call(
                            &call(world, "sqlite_support:Path", Args::new([db_path.clone()]))
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    "as_uri",
                    Args::default(),
                )
                .await?,
            &text("?mode=ro"),
        )
        .await
    })
}

/// `sqlite_support:_read_proc_argv`
fn read_proc_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let mut raw = Val::None;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("/proc/");
                        shown_4 += &shown(world, &pid, ' ', "").await?;
                        shown_4.push_str("/cmdline");
                        Val::from(shown_4)
                    },
                    text("rb"),
                ]),
            )
            .await?;
            let entered_5 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_5;
                raw = world.call(&handle, "read", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            if !world.is_true(&raw).await? {
                return Ok(Flow::Return(Val::None));
            }
            let argv = world
                .call(
                    &world
                        .call(&raw, "decode", Args::new([text("utf-8"), text("replace")]))
                        .await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?;
            if equal(world, &item(world, &argv, &Val::Int(-1)).await?, &text("")).await? {
                world.call(&argv, "pop", Args::default()).await?;
            }
            return Ok(Flow::Return({
                let first_6 = argv.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::None
                }
            }));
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:describe_holder_pid`
fn describe_holder_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut argv = call(
            world,
            "sqlite_support:_read_proc_argv",
            Args::new([pid.clone()]),
        )
        .await?;
        if argv.is_none() && (!world.look_up("sqlite_support:psutil").await?.is_none()) {
            let mut done_1 = block(async {
                argv = {
                    let first_2 = world
                        .call(
                            &world
                                .call(
                                    &world.look_up("sqlite_support:psutil").await?,
                                    "Process",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                            "cmdline",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        argv = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        let who = if world.is_true(&argv).await? {
            item(
                world,
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world
                            .call(
                                &world
                                    .call(
                                        &text(" "),
                                        "join",
                                        Args::new([list({
                                            let mut all_4 = Vec::new();
                                            all_4.push(
                                                call(
                                                    world,
                                                    "posixpath:basename",
                                                    Args::new([
                                                        item(world, &argv, &Val::Int(0)).await?
                                                    ]),
                                                )
                                                .await?,
                                            );
                                            all_4.extend(
                                                world
                                                    .items(
                                                        &item(
                                                            world,
                                                            &argv,
                                                            &slice(
                                                                world,
                                                                Val::Int(1),
                                                                Val::None,
                                                                Val::None,
                                                            )
                                                            .await?,
                                                        )
                                                        .await?,
                                                    )
                                                    .await?,
                                            );
                                            all_4
                                        })]),
                                    )
                                    .await?,
                                "split",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                &slice(world, Val::None, Val::Int(80), Val::None).await?,
            )
            .await?
        } else {
            text("command line unavailable")
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("PID ");
            shown_5 += &shown(world, &pid, ' ', "").await?;
            shown_5.push_str(" (");
            shown_5 += &shown(world, &who, ' ', "").await?;
            shown_5.push_str(")");
            Val::from(shown_5)
        })
    })
}

/// `sqlite_support:secure_db_files`
fn secure_db_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let create_main = locals.take("create_main");
        let best_effort_log = locals.take("best_effort_log");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::None);
        }
        let main_path = db_path.clone();
        if world.is_true(&create_main).await? {
            let mut flags = op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_WRONLY").await?,
                    &world.look_up("os:O_CREAT").await?,
                )
                .await?,
                &world.look_up("os:O_EXCL").await?,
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
                flags = change(
                    world,
                    Op::Or,
                    &flags,
                    &world.look_up("os:O_NOFOLLOW").await?,
                )
                .await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("os").await?, text("O_CLOEXEC")]),
                    )
                    .await?,
                )
                .await?
            {
                flags =
                    change(world, Op::Or, &flags, &world.look_up("os:O_CLOEXEC").await?).await?;
            }
            let mut fd = Val::None;
            let mut done_1 = block(async {
                fd = call(
                    world,
                    "os:open",
                    Args::new([main_path.clone(), flags.clone(), Val::Int(384)]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:FileExistsError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_2, &world.name("builtins:IsADirectoryError")?).await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            } else if matches!(done_1, Ok(Flow::Next)) {
                done_1 = block(async {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let mut st = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                main_path.clone(),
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
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let path = thing_4;
            let mut done_5 = block(async {
                let mut done_6 = block(async {
                    st = call(world, "os:lstat", Args::new([path.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:FileNotFoundError")?).await? {
                        done_6 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_6? {
                    flow @ Flow::Continue => return Ok(flow),
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "stat:S_ISREG",
                            Args::new([world.get(&st, "st_mode").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    call(world, "os:chmod", Args::new([path.clone(), Val::Int(384)])).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_5 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                    done_5 = block(async {
                        if best_effort_log.is_none() {
                            return Err(error_8.clone());
                        }
                        world
                            .call(
                                &best_effort_log,
                                "debug",
                                Args::new([text("Failed to restrict SQLite file permissions")])
                                    .with("exc_info", error_8.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        Ok(Val::None)
    })
}

/// `sqlite_support:_rw_or_vanished`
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

/// `sqlite_support:preflight_db_writability`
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
                        "sqlite_support:Path",
                        Args::new([
                            call(world, "sqlite_support:get_hermes_home", Args::default()).await?,
                        ]),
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
                            "sqlite_support:_rw_or_vanished",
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
                        &world.look_up("sqlite_support:logger").await?,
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

/// `sqlite_support:_reapply_durability_barriers`
fn reapply_durability_barriers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            call(
                world,
                "sqlite_support:_apply_macos_checkpoint_barrier",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "sqlite_support:_enforce_macos_synchronous_full",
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

/// `sqlite_support:apply_durability_barriers`
fn apply_durability_barriers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let ok_ = call(
            world,
            "sqlite_support:_reapply_durability_barriers",
            Args::new([conn.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            let mut raw_synchronous = Val::None;
            if !{
                raw_synchronous = world
                    .call(
                        &cfg_get,
                        "__call__",
                        Args::new([
                            world
                                .call(&load_config_readonly, "__call__", Args::default())
                                .await?,
                            text("database"),
                            text("synchronous"),
                        ])
                        .with("default", Val::None),
                    )
                    .await?;
                raw_synchronous.clone()
            }
            .is_none()
            {
                call(
                    world,
                    "sqlite_support:_apply_synchronous_pragma",
                    Args::new([conn.clone(), raw_synchronous.clone()])
                        .with("db_label", text("state.db (guest)")),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(ok_.clone())
    })
}

/// `sqlite_support:schema_not_built`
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

/// `sqlite_support:is_zeroed_sqlite_file`
fn is_zeroed_sqlite_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let probe_bytes = locals.take("probe_bytes");
        let force = locals.take("force");
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&path, "is_file", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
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
        let has_live_connection = world
            .look_up("hermes_cli.sqlite_safe_read:has_live_connection")
            .await?;
        let read_header_bytes_preopen = world
            .look_up("hermes_cli.sqlite_safe_read:read_header_bytes_preopen")
            .await?;
        if !world.is_true(&force).await?
            && world
                .is_true(
                    &world
                        .call(&has_live_connection, "__call__", Args::new([path.clone()]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let head = world
            .call(
                &read_header_bytes_preopen,
                "__call__",
                Args::new([path.clone()])
                    .with(
                        "length",
                        call(
                            world,
                            "builtins:max",
                            Args::new([Val::Int(16), probe_bytes.clone()]),
                        )
                        .await?,
                    )
                    .with("force", force.clone()),
            )
            .await?;
        Ok(Val::Bool(
            !head.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &head,
                                "startswith",
                                Args::new([Val::from(vec![
                                    83, 81, 76, 105, 116, 101, 32, 102, 111, 114, 109, 97, 116, 32,
                                    51,
                                ])]),
                            )
                            .await?,
                    )
                    .await?)
                && !(world
                    .is_true(&call(world, "builtins:any", Args::new([head.clone()])).await?)
                    .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("sqlite_support:_mode_from_row", mode_from_row),
    code!("sqlite_support:_on_disk_journal_mode", on_disk_journal_mode),
    code!("sqlite_support:_apply_wal_size_limit", apply_wal_size_limit),
    code!("sqlite_support:_darwin_pragma", darwin_pragma),
    code!(
        "sqlite_support:_apply_macos_checkpoint_barrier",
        apply_macos_checkpoint_barrier
    ),
    code!(
        "sqlite_support:_enforce_macos_synchronous_full",
        enforce_macos_synchronous_full
    ),
    code!("sqlite_support:_apply_wal_companions", apply_wal_companions),
    code!(
        "sqlite_support:is_sqlite_wal_reset_vulnerable",
        is_sqlite_wal_reset_vulnerable
    ),
    code!("sqlite_support:sqlite_source_id", sqlite_source_id),
    code!("sqlite_support:_database_has_content", database_has_content),
    code!("sqlite_support:resolve_journal_mode", resolve_journal_mode),
    code!(
        "sqlite_support:routed_sessions_setting",
        routed_sessions_setting
    ),
    code!(
        "sqlite_support:_journal_mode_explicitly_configured",
        journal_mode_explicitly_configured
    ),
    code!(
        "sqlite_support:_network_fs_new_store_mode",
        network_fs_new_store_mode
    ),
    code!("sqlite_support:_mountinfo_fstype", mountinfo_fstype),
    code!("sqlite_support:_detect_cross_vm_fs", detect_cross_vm_fs),
    code!("sqlite_support:path_on_cross_vm_fs", path_on_cross_vm_fs),
    code!("sqlite_support:_detect_network_fs", detect_network_fs),
    code!("sqlite_support:_path_on_network_fs", path_on_network_fs),
    code!("sqlite_support:_connection_db_file", connection_db_file),
    code!(
        "sqlite_support:_verify_configured_delete",
        verify_configured_delete
    ),
    code!(
        "sqlite_support:apply_wal_with_fallback",
        apply_wal_with_fallback
    ),
    code!("sqlite_support:_enable_wal", enable_wal),
    code!(
        "sqlite_support:_enable_wal.<locals>._wal_activated",
        enable_wal_wal_activated
    ),
    code!(
        "sqlite_support:_set_journal_mode_no_wait",
        set_journal_mode_no_wait
    ),
    code!(
        "sqlite_support:_warn_existing_wal_on_cross_vm_fs",
        warn_existing_wal_on_cross_vm_fs
    ),
    code!(
        "sqlite_support:_warn_existing_wal_on_network_fs",
        warn_existing_wal_on_network_fs
    ),
    code!(
        "sqlite_support:_apply_delete_for_wal_reset_bug",
        apply_delete_for_wal_reset_bug
    ),
    code!(
        "sqlite_support:wal_reset_repair_hint",
        wal_reset_repair_hint
    ),
    code!("sqlite_support:_log_once", log_once),
    code!(
        "sqlite_support:_log_wal_reset_bug_once",
        log_wal_reset_bug_once
    ),
    code!(
        "sqlite_support:_log_journal_mode_upgrade_once",
        log_journal_mode_upgrade_once
    ),
    code!(
        "sqlite_support:resolve_synchronous_level",
        resolve_synchronous_level
    ),
    code!(
        "sqlite_support:_apply_synchronous_pragma",
        apply_synchronous_pragma
    ),
    code!(
        "sqlite_support:apply_database_pragmas",
        apply_database_pragmas
    ),
    code!("sqlite_support:_version_tuple", version_tuple),
    code!(
        "sqlite_support:_is_sqlite_wal_reset_vulnerable",
        is_sqlite_wal_reset_vulnerable_2
    ),
    code!("sqlite_support:open_db", open_db),
    code!(
        "sqlite_support:add_column_if_missing",
        add_column_if_missing
    ),
    code!("sqlite_support:read_only_db_uri", read_only_db_uri),
    code!("sqlite_support:_read_proc_argv", read_proc_argv),
    code!("sqlite_support:describe_holder_pid", describe_holder_pid),
    code!("sqlite_support:secure_db_files", secure_db_files),
    code!("sqlite_support:_rw_or_vanished", rw_or_vanished),
    code!(
        "sqlite_support:preflight_db_writability",
        preflight_db_writability
    ),
    code!(
        "sqlite_support:_reapply_durability_barriers",
        reapply_durability_barriers
    ),
    code!(
        "sqlite_support:apply_durability_barriers",
        apply_durability_barriers
    ),
    code!("sqlite_support:schema_not_built", schema_not_built),
    code!(
        "sqlite_support:is_zeroed_sqlite_file",
        is_zeroed_sqlite_file
    ),
];
