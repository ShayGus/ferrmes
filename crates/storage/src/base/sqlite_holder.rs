//! `persistence.sqlite._holder` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._holder:_ensure_test_isolation`
fn ensure_test_isolation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        if world
            .is_true(
                &world
                    .look_up("persistence.sqlite._holder:_STATE_DB_GUARD_BYPASS")
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([world
                            .look_up("persistence.sqlite._holder:_STATE_DB_GUARD_BYPASS_ENV")
                            .await?]),
                    )
                    .await?,
                )
                .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._holder:_in_test_context",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite._holder:Path",
                                Args::new([db_path.clone()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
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
        let roots = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &Val::tuple([call(
                    world,
                    "persistence.sqlite._holder:_real_platform_state_root",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let r = thing_5;
                if !!r.is_none() {
                    continue;
                }
                all_3.push(r.clone());
            }
            all_3
        });
        let mut each_6 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._holder:_STATE_DB_GUARD_EXTRA_DENY_ROOTS")
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let extra = thing_7;
            let mut done_8 = block(async {
                world
                    .call(
                        &roots,
                        "append",
                        Args::new([world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "persistence.sqlite._holder:Path",
                                            Args::new([extra.clone()]),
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
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    done_8 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        let mut each_10 = Each::of(world, &roots).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let root = thing_11;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._holder:_is_production_state_db",
                        Args::new([resolved.clone(), root.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("live-system guard: test attempted to open production state.db at ");
shown_12 += &shown(world, &resolved, ' ', "").await?;
shown_12.push_str(" (under real Hermes root ");
shown_12 += &shown(world, &root, ' ', "").await?;
shown_12.push_str("). Tests must run against a temporary HERMES_HOME — pass an explicit tmp db_path or let the hermetic conftest redirect HERMES_HOME. If this test genuinely needs the live database, mark it with @pytest.mark.live_system_guard_bypass — or, for a spawned child process, export ");
shown_12 += &shown(world, &world.look_up("persistence.sqlite._holder:_STATE_DB_GUARD_BYPASS_ENV").await?, ' ', "").await?;
shown_12.push_str("=1 in its environment.");
Val::from(shown_12) }])).await?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:_secure_state_db_files`
fn secure_state_db_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let create_main = locals.take("create_main");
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
                st = call(world, "os:lstat", Args::new([path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:FileNotFoundError")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISLNK",
                        Args::new([world.get(&st, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?
            {
                if (equal(world, &path, &main_path).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._holder:_is_operator_store_link",
                                Args::new([path.clone(), st.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    continue;
                }
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([
                            world.look_up("errno:ELOOP").await?,
                            call(
                                world,
                                "os:strerror",
                                Args::new([world.look_up("errno:ELOOP").await?]),
                            )
                            .await?,
                            call(world, "builtins:str", Args::new([path.clone()])).await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISREG",
                        Args::new([world.get(&st, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            call(
                world,
                "persistence.sqlite._holder:_chmod_pinned_inode",
                Args::new([path.clone(), Val::Int(384)]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:_close_time_checkpoint_configurable`
fn close_time_checkpoint_configurable(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = Val::Bool(
                !call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.look_up("sqlite3").await?,
                        text("SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE"),
                        Val::None,
                    ]),
                )
                .await?
                .is_none(),
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        world.look_up("sqlite3:Connection").await?,
                        text("setconfig"),
                    ]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite._holder:_wal_header_damage`
fn wal_header_damage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let wal_path = op(
            world,
            Op::Add,
            &call(world, "os:fspath", Args::new([db_path.clone()])).await?,
            &text("-wal"),
        )
        .await?;
        let mut head = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([wal_path.clone(), text("rb")]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                head = world.call(&fh, "read", Args::new([Val::Int(32)])).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_6 = String::new();
                        shown_6.push_str("an unreadable WAL header (");
                        shown_6 += &shown(world, &exc, ' ', "").await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&head).await? {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(32),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok({
                let mut shown_7 = String::new();
                shown_7.push_str("a truncated WAL header (");
                shown_7 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([head.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" bytes)");
                Val::from(shown_7)
            });
        }
        let [part_8, part_9, part_10] = unpack(
            world,
            &call(
                world,
                "struct:unpack",
                Args::new([
                    text(">III"),
                    item(
                        world,
                        &head,
                        &slice(world, Val::None, Val::Int(12), Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        let magic = part_8;
        let version = part_9;
        let page_size = part_10;
        if (!contains(
            world,
            &Val::tuple([Val::Int(931_071_618), Val::Int(931_071_619)]),
            &magic,
        )
        .await?)
            || (!equal(world, &version, &Val::Int(3_007_000)).await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &page_size,
                        &op(world, Op::Sub, &page_size, &Val::Int(1)).await?,
                    )
                    .await?,
                )
                .await?
            || !('compare: {
                let side_13 = Val::Int(512);
                let side_11 = page_size.clone();
                if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_12 = Val::Int(65_536);
                if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(text("a WAL header SQLite did not write"));
        }
        let words = call(
            world,
            "struct:unpack",
            Args::new([
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &Val::tuple([text("<"), text(">")]),
                        &op(world, Op::And, &magic, &Val::Int(1)).await?,
                    )
                    .await?,
                    &text("6I"),
                )
                .await?,
                item(
                    world,
                    &head,
                    &slice(world, Val::None, Val::Int(24), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let value_14 = Val::Int(0);
        let mut s0 = value_14.clone();
        let mut s1 = value_14.clone();
        let mut each_15 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([Val::Int(0), Val::Int(6), Val::Int(2)]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let i = thing_16;
            s0 = op(
                world,
                Op::And,
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &s0, &item(world, &words, &i).await?).await?,
                    &s1,
                )
                .await?,
                &Val::Int(4_294_967_295),
            )
            .await?;
            s1 = op(
                world,
                Op::And,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &s1,
                        &item(world, &words, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                    )
                    .await?,
                    &s0,
                )
                .await?,
                &Val::Int(4_294_967_295),
            )
            .await?;
        }
        if !equal(
            world,
            &Val::tuple([s0.clone(), s1.clone()]),
            &call(
                world,
                "struct:unpack",
                Args::new([
                    text(">II"),
                    item(
                        world,
                        &head,
                        &slice(world, Val::Int(24), Val::Int(32), Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?
        {
            return Ok(text("a WAL header with a bad checksum"));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:_foreign_state_db_holders`
fn foreign_state_db_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        world
            .call(
                &world
                    .look_up("persistence.sqlite._holder:_state_holders")
                    .await?,
                "foreign_state_db_holders",
                Args::new([db_path.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite._holder:set_token_delta_applier`
fn set_token_delta_applier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let applier = locals.take("applier");
        put_global(
            world,
            "persistence.sqlite._holder",
            "_token_delta_applier",
            applier.clone(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:_apply_token_delta`
fn apply_token_delta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let kwargs = locals.take("kwargs");
        if world
            .look_up("persistence.sqlite._holder:_token_delta_applier")
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "no usage delta applier is registered for the accounting queue",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite._holder:_token_delta_applier",
            Args::new([holder.clone(), session_id.clone(), kwargs.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:ReadHolder._read_ctx`
fn read_holder_read_ctx(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite._holder:ReadHolder._read_one`
fn read_holder_read_one(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite._holder:ReadHolder._read_all`
fn read_holder_read_all(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite._holder:ReadHolder.flush_token_counts`
fn read_holder_flush_token_counts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite._holder:ReadHolder.flush_for_read`
fn read_holder_flush_for_read(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite._holder:StoreHolder._store_system_prompt`
fn store_holder_store_system_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let system_prompt = locals.take("system_prompt");
        if system_prompt.is_none() {
            return Ok(Val::None);
        }
        let prompt_hash = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(&system_prompt, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT OR IGNORE INTO system_prompts (hash, prompt) VALUES (?, ?)"),
                    Val::tuple([prompt_hash.clone(), system_prompt.clone()]),
                ]),
            )
            .await?;
        Ok(prompt_hash.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._close_connection_quietly`
fn store_holder_close_connection_quietly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if conn.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._holder:logger").await?,
                            "debug",
                            Args::new([text("Could not close a SessionDB connection")])
                                .with("exc_info", error_2.clone()),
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

/// `persistence.sqlite._holder:StoreHolder._close_conn_logged`
fn store_holder_close_conn_logged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let label = locals.take("label");
        let mut done_1 = block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._holder:logger").await?,
                            "warning",
                            Args::new([
                                text("%s close failed for %s: %s"),
                                label.clone(),
                                world.get(&this, "db_path").await?,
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

/// `persistence.sqlite._holder:StoreHolder.__init__`
fn store_holder_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db_path = locals.take("db_path");
        let read_only = locals.take("read_only");
        let creation_site = locals.take("creation_site");
        let read_patience_s = locals.take("read_patience_s");
        let check_drift = locals.take("check_drift");
        let record_init_error = locals.take("record_init_error");
        world.set(&this, "db_path", db_path.clone()).await?;
        call(
            world,
            "persistence.sqlite._holder:_ensure_test_isolation",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        world.set(&this, "read_only", read_only.clone()).await?;
        world
            .set(
                &this,
                "_read_busy_timeout_s",
                if read_patience_s.is_none() {
                    world
                        .look_up("persistence.sqlite._holder:_READ_BUSY_TIMEOUT_S")
                        .await?
                } else {
                    read_patience_s.clone()
                },
            )
            .await?;
        world
            .set(&this, "_check_drift", check_drift.clone())
            .await?;
        world
            .set(&this, "_record_init_error", record_init_error.clone())
            .await?;
        world
            .set(&this, "_creation_site", {
                let first_1 = creation_site.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("unknown")
                }
            })
            .await?;
        let mut caller = Val::None;
        let mut done_2 = block(async {
            if creation_site.is_none() {
                caller = call(world, "sys:_getframe", Args::new([Val::Int(1)])).await?;
                world
                    .set(&this, "_creation_site", {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(
                            world,
                            &world
                                .call(
                                    &world.get(&caller, "f_globals").await?,
                                    "get",
                                    Args::new([text("__name__"), text("?")]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(".");
                        shown_3 +=
                            &shown(world, &world.get(&caller, "f_code.co_name").await?, ' ', "")
                                .await?;
                        shown_3.push_str(":");
                        shown_3 +=
                            &shown(world, &world.get(&caller, "f_lineno").await?, ' ', "").await?;
                        Val::from(shown_3)
                    })
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        block(async {
            caller = Val::None;
            Ok(Flow::Next)
        })
        .await?;
        done_2?;
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_read_pool",
                call(
                    world,
                    "queue:LifoQueue",
                    Args::default().with(
                        "maxsize",
                        world
                            .look_up("persistence.sqlite._holder:_READ_POOL_MAX")
                            .await?,
                    ),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_thread_read_conn",
                call(world, "threading:local", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_read_budget",
                call(
                    world,
                    "persistence.sqlite._holder:_read_budget_for",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_read_permits",
                world.get(&this, "_read_budget.permits").await?,
            )
            .await?;
        world
            .set(
                &this,
                "_read_conns_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_read_conns_closed", Val::Bool(false))
            .await?;
        world
            .set(&this, "_read_open_failed_at", Val::Float(0.0))
            .await?;
        let [part_6, part_7] = unpack(world, &Val::tuple([Val::Bool(false), Val::Int(0)])).await?;
        world.set(&this, "_wal_active", part_6).await?;
        world.set(&this, "_write_count", part_7).await?;
        world.set(&this, "_db_file_identity", Val::None).await?;
        world
            .set(&this, "_db_file_application_id", Val::Int(0))
            .await?;
        world
            .set(&this, "_db_sidecar_identity", NewDict::default().done())
            .await?;
        let value_8 = Val::Bool(false);
        world.set(&this, "_db_replaced", value_8.clone()).await?;
        world
            .set(&this, "_db_wal_generation_lost", value_8.clone())
            .await?;
        world
            .set(&this, "_retired_generation_capture", Val::None)
            .await?;
        world
            .set(
                &this,
                "_retired_capture_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_retire_connection", Val::None).await?;
        world
            .set(&this, "_connection_pinned", Val::Bool(false))
            .await?;
        world
            .set(&this, "_wal_lock_guard", NewDict::default().done())
            .await?;
        let [part_9, part_10] = unpack(world, &Val::tuple([Val::Bool(false), text("")])).await?;
        world.set(&this, "_db_corrupt", part_9).await?;
        world.set(&this, "_db_corrupt_reason", part_10).await?;
        world
            .set(&this, "_fts_usermerge_floor_applied", Val::Bool(false))
            .await?;
        let value_11 = Val::Bool(false);
        world.set(&this, "_fts_enabled", value_11.clone()).await?;
        world.set(&this, "_fts_stale", value_11.clone()).await?;
        world
            .set(&this, "_trigram_available", value_11.clone())
            .await?;
        world
            .set(&this, "_fts_unavailable_warned", Val::Bool(false))
            .await?;
        world
            .set(&this, "_trigram_unavailable_warned", Val::Bool(false))
            .await?;
        world
            .set(&this, "_fts_deferred_holder_pids", Val::None)
            .await?;
        world
            .set(&this, "_fts_stale_retry_after", Val::Float(0.0))
            .await?;
        world
            .set(&this, "_fts_stale_retry_interval", Val::Float(0.0))
            .await?;
        world
            .set(&this, "_message_columns_cache", Val::None)
            .await?;
        world
            .set(
                &this,
                "_snapshot_pins",
                call(world, "threading:local", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_conn", Val::None).await?;
        world
            .set(
                &this,
                "_token_queue",
                call(world, "persistence.sqlite._holder:deque", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_token_queue_cond",
                call(
                    world,
                    "threading:Condition",
                    Args::new([call(world, "threading:Lock", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_token_writer_thread", Val::None).await?;
        let value_12 = Val::Bool(false);
        world
            .set(&this, "_token_writer_stop", value_12.clone())
            .await?;
        world
            .set(&this, "_token_writer_busy", value_12.clone())
            .await?;
        world.set(&this, "_token_atexit_hook", Val::None).await?;
        world
            .set(&this, "_shared_registry_owned", Val::Bool(false))
            .await?;
        let mut initialization_complete = Val::Bool(false);
        let mut done_13 = block(async {
            if world.is_true(&read_only).await? {
                world
                    .call(&this, "_open_read_only", Args::default())
                    .await?;
            } else {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._holder:_close_time_checkpoint_configurable",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?)
                {
                    world
                        .set(
                            &this,
                            "_retire_connection",
                            call(
                                world,
                                "persistence.sqlite._holder:_prepare_connection_retirement",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?;
                }
                world.call(&this, "_open_writer", Args::default()).await?;
            }
            world
                .call(&this, "_record_db_file_identity", Args::default())
                .await?;
            initialization_complete = Val::Bool(true);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_13 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_14.clone());
                done_13 = block(async {
                    if world
                        .is_true(&world.get(&this, "_record_init_error").await?)
                        .await?
                        && !(world
                            .is_true(&world.get(&this, "_check_drift").await?)
                            .await?)
                    {
                        call(
                            world,
                            "persistence.sqlite._holder:set_last_init_error",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(world, "builtins:type", Args::new([exc.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_15.push_str(": ");
                                shown_15 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_15)
                            }]),
                        )
                        .await?;
                    }
                    return Err(error_14.clone());
                })
                .await;
            }
        }
        block(async {
            if !world.is_true(&initialization_complete).await? {
                let [part_17, part_18] = unpack(
                    world,
                    &Val::tuple([world.get(&this, "_conn").await?, Val::None]),
                )
                .await?;
                let conn = part_17;
                world.set(&this, "_conn", part_18).await?;
                world
                    .call(
                        &this,
                        "_close_connection_quietly",
                        Args::new([conn.clone()]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "_read_budget").await?,
                        "register",
                        Args::new([this.clone()]),
                    )
                    .await?;
                call(
                    world,
                    "persistence.sqlite._holder:_register_test_instance",
                    Args::new([this.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_13?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._open_writer`
fn store_holder_open_writer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite._holder:mkdir_under_hermes_home",
            Args::new([world.get(&this, "db_path.parent").await?]),
        )
        .await?;
        let mut done_1 = block(async {
if !(world.is_true(&world.call(&world.get(&this, "db_path").await?, "exists", Args::default()).await?).await?) || world.is_true(&call(world, "persistence.sqlite._holder:has_invalid_sqlite_header_preopen", Args::new([world.get(&this, "db_path").await?])).await?).await? {
call(world, "persistence.sqlite._holder:preflight_db_writability", Args::new([world.get(&this, "db_path").await?]).with("db_label", text("state.db")).with("directory_only", Val::Bool(true))).await?;
let scope_2 = call(world, "persistence.sqlite._holder:quarantine_cross_process_lock", Args::new([world.get(&this, "db_path").await?])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let lock_acquired = entered_4;
if !world.is_true(&lock_acquired).await? {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("startup quarantine lock for %s not acquired within 5s; proceeding"), world.get(&this, "db_path").await?])).await?;
}
call(world, "persistence.sqlite._holder:preflight_db_writability", Args::new([world.get(&this, "db_path").await?]).with("db_label", text("state.db"))).await?;
world.call(&this, "_handle_quarantine_if_invalid", Args::default().with("already_locked", lock_acquired.clone())).await?;
world.call(&this, "_connect_and_init_with_lock_patience", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
}
else {
call(world, "persistence.sqlite._holder:preflight_db_writability", Args::new([world.get(&this, "db_path").await?]).with("db_label", text("state.db"))).await?;
world.call(&this, "_handle_quarantine_if_invalid", Args::default().with("already_locked", Val::Bool(false))).await?;
world.call(&this, "_connect_and_init_with_lock_patience", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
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
if !(world.is_true(&call(world, "persistence.sqlite._holder:is_malformed_schema_error", Args::new([exc.clone()])).await?).await?) || !(world.is_true(&call(world, "persistence.sqlite._holder:_claim_repair_attempt", Args::new([world.get(&this, "db_path").await?])).await?).await?) {
return Err(error_5.clone());
}
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "error", Args::new([text("state.db schema is malformed (%s) — attempting automatic repair (a backup copy is made first)."), exc.clone()])).await?;
world.call(&this, "_close_connection_quietly", Args::new([world.get(&this, "_conn").await?])).await?;
if !(world.is_true(&world.call(&call(world, "persistence.sqlite._holder:repair_state_db_schema", Args::new([world.get(&this, "db_path").await?])).await?, "get", Args::new([text("repaired")])).await?).await?) {
return Err(error_5.clone());
}
world.call(&this, "_connect_and_init_with_lock_patience", Args::default()).await?;
Ok(Flow::Next)
}).await;
            }
        }
        done_1?;
        world
            .call(&this, "_ensure_db_file_generation", Args::default())
            .await?;
        if world
            .is_true(&world.get(&this, "_wal_active").await?)
            .await?
        {
            world
                .set(
                    &this,
                    "_wal_lock_guard",
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._holder:_lockguard")
                                .await?,
                            "hold",
                            Args::new([world.get(&this, "db_path").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._open_read_only`
fn store_holder_open_read_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut conn = Val::None;
        let mut drift = Val::None;
        let mut cursor = Val::None;
        let mut ioerr = Val::None;
        let mut transient = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_ATTEMPTS")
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
                let value_4 = world
                    .call(
                        &this,
                        "_connect_read_only",
                        Args::default()
                            .with("timeout", world.get(&this, "_read_busy_timeout_s").await?),
                    )
                    .await?;
                world.set(&this, "_conn", value_4.clone()).await?;
                conn = value_4.clone();
                let mut done_5 = block(async {
                    call(
                        world,
                        "persistence.sqlite._holder:apply_database_pragmas",
                        Args::new([conn.clone()]).with("db_label", text("state.db")),
                    )
                    .await?;
                    if world
                        .is_true(&world.get(&this, "_check_drift").await?)
                        .await?
                        && world
                            .is_true(&{
                                drift = call(
                                    world,
                                    "persistence.sqlite._holder:declared_schema_drift",
                                    Args::new([
                                        conn.clone(),
                                        world.get(&this, "db_path.parent").await?,
                                    ]),
                                )
                                .await?;
                                drift.clone()
                            })
                            .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "persistence.sqlite._holder:DeclarativeDrift",
                                Args::new([drift.clone()]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    cursor = world.call(&conn, "cursor", Args::default()).await?;
                    world
                        .set(
                            &this,
                            "_fts_enabled",
                            Val::Bool(matches!(
                                call(
                                    world,
                                    "persistence.sqlite._holder:_fts_table_probe",
                                    Args::new([this.clone(), cursor.clone(), text("messages_fts")])
                                )
                                .await?,
                                Val::Bool(true)
                            )),
                        )
                        .await?;
                    if world
                        .is_true(&world.get(&this, "_fts_enabled").await?)
                        .await?
                    {
                        world
                            .set(
                                &this,
                                "_trigram_available",
                                Val::Bool(matches!(
                                    call(
                                        world,
                                        "persistence.sqlite._holder:_fts_table_probe",
                                        Args::new([
                                            this.clone(),
                                            cursor.clone(),
                                            text("messages_fts_trigram")
                                        ])
                                    )
                                    .await?,
                                    Val::Bool(true)
                                )),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                        done_5 = block(async {
                            world.set(&this, "_conn", Val::None).await?;
                            world
                                .call(
                                    &this,
                                    "_close_connection_quietly",
                                    Args::new([conn.clone()]),
                                )
                                .await?;
                            return Err(error_6.clone());
                        })
                        .await;
                    }
                }
                done_5?;
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    ioerr = Val::from(error_7.clone());
                    done_3 = block(async {
                        transient = Val::Bool(
                            contains(
                                world,
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([ioerr.clone()]))
                                            .await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                &world
                                    .look_up("persistence.sqlite._holder:_DISK_IO_ERROR_MARKER")
                                    .await?,
                            )
                            .await?,
                        );
                        if (ordered(
                            world,
                            &attempt,
                            &world
                                .look_up(
                                    "persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_ATTEMPTS",
                                )
                                .await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                            || !world.is_true(&transient).await?
                        {
                            return Err(error_7.clone());
                        }
                        call(
                            world,
                            "time:sleep",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_BACKOFF_S",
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
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._connect_read_only`
fn store_holder_connect_read_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        let conn = call(
            world,
            "persistence.sqlite._holder:_connect_tracked_db",
            Args::new([call(
                world,
                "persistence.sqlite._holder:read_only_db_uri",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?])
            .with("tracking_path", world.get(&this, "db_path").await?)
            .with("uri", Val::Bool(true))
            .with("check_same_thread", Val::Bool(false))
            .with("timeout", timeout.clone())
            .with("isolation_level", Val::None),
        )
        .await?;
        world
            .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
            .await?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._handle_quarantine_if_invalid`
fn store_holder_handle_quarantine_if_invalid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let already_locked = locals.take("already_locked");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "db_path").await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._holder:has_invalid_sqlite_header_preopen",
                        Args::new([world.get(&this, "db_path").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut zsize = Val::None;
        let mut done_1 = block(async {
            zsize = world
                .get(
                    &world
                        .call(&world.get(&this, "db_path").await?, "stat", Args::default())
                        .await?,
                    "st_size",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    zsize = Val::Int(-1);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let qpath = call(
            world,
            "persistence.sqlite._holder:quarantine_invalid_state_db",
            Args::new([world.get(&this, "db_path").await?])
                .with("already_locked", already_locked.clone()),
        )
        .await?;
        let where_ = if world.is_true(&qpath).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str("moved aside to ");
                shown_3 += &shown(world, &qpath, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            text("left in place (it could not be moved aside)")
        };
        let msg = {
            let mut shown_4 = String::new();
            shown_4.push_str("state.db was empty or damaged (");
            shown_4 += &shown(world, &zsize, ' ', "").await?;
            shown_4.push_str(" bytes) and has been ");
            shown_4 += &shown(world, &where_, ' ', "").await?;
            shown_4.push_str("; Hermes started with a fresh, empty session database. To bring old sessions back, run `hermes sessions recover --source ");
            shown_4 += &shown(
                world,
                &{
                    let first_5 = qpath.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        world.get(&this, "db_path").await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_4.push_str(" --inspect-only`, or restore a snapshot with `/snapshot list` then `/snapshot restore <id>` (terminal `hermes` chat only).");
            Val::from(shown_4)
        };
        world
            .call(
                &world.look_up("persistence.sqlite._holder:logger").await?,
                "error",
                Args::new([msg.clone()]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite._holder:set_last_init_error",
            Args::new([msg.clone()]),
        )
        .await?;
        if qpath.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "db_path").await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._holder:has_invalid_sqlite_header_preopen",
                        Args::new([world.get(&this, "db_path").await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(world, "sqlite3:DatabaseError", Args::new([msg.clone()])).await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._open_writer_conn`
fn store_holder_open_writer_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = call(
            world,
            "persistence.sqlite._holder:_connect_tracked_db",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?])
            .with("check_same_thread", Val::Bool(false))
            .with("timeout", Val::Float(1.0))
            .with("isolation_level", Val::None),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
                .await?;
            let mode = call(
                world,
                "persistence.sqlite._holder:apply_wal_with_fallback",
                Args::new([conn.clone()]).with("db_label", text("state.db")),
            )
            .await?;
            world
                .set(
                    &this,
                    "_wal_active",
                    Val::Bool(
                        (equal(world, &mode, &text("wal")).await?)
                            && (equal(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite._holder:_on_disk_journal_mode",
                                    Args::new([conn.clone()]),
                                )
                                .await?,
                                &text("wal"),
                            )
                            .await?),
                    ),
                )
                .await?;
            call(
                world,
                "persistence.sqlite._holder:_secure_state_db_files",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite._holder:apply_database_pragmas",
                Args::new([conn.clone()]).with("db_label", text("state.db")),
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([text("PRAGMA foreign_keys=ON")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &this,
                            "_close_connection_quietly",
                            Args::new([conn.clone()]),
                        )
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._connect_and_init`
fn store_holder_connect_and_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite._holder:refuse_deleted_wal_generation",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._holder:_secure_state_db_files",
            Args::new([world.get(&this, "db_path").await?]).with("create_main", Val::Bool(true)),
        )
        .await?;
        world
            .set(
                &this,
                "_conn",
                world
                    .call(&this, "_open_writer_conn", Args::default())
                    .await?,
            )
            .await?;
        call(
            world,
            "persistence.sqlite._holder:_init_schema",
            Args::new([this.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._connect_and_init_with_lock_patience`
fn store_holder_connect_and_init_with_lock_patience(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world.get(&this, "_WRITE_PATIENCE_S").await?,
        )
        .await?;
        let mut exc = Val::None;
        let mut now = Val::None;
        let mut jitter = Val::None;
        loop {
            let mut done_1 = block(async {
                world
                    .call(&this, "_connect_and_init", Args::default())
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
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._holder:is_sqlite_lock_error",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            return Err(error_2.clone());
                        }
                        world
                            .call(
                                &this,
                                "_close_connection_quietly",
                                Args::new([world.get(&this, "_conn").await?]),
                            )
                            .await?;
                        now = call(world, "time:monotonic", Args::default()).await?;
                        if ordered(world, &now, &deadline, std::cmp::Ordering::is_ge).await? {
                            call(
                                world,
                                "persistence.sqlite._holder:log_write_lock_holders",
                                Args::new([
                                    world.get(&this, "db_path").await?,
                                    world.get(&this, "_WRITE_PATIENCE_S").await?,
                                ]),
                            )
                            .await?;
                            return Err(error_2.clone());
                        }
                        jitter = call(
                            world,
                            "random:uniform",
                            Args::new([
                                world.get(&this, "_WRITE_RETRY_SLOW_MIN_S").await?,
                                world.get(&this, "_WRITE_RETRY_SLOW_MAX_S").await?,
                            ]),
                        )
                        .await?;
                        call(
                            world,
                            "time:sleep",
                            Args::new([call(
                                world,
                                "builtins:min",
                                Args::new([
                                    jitter.clone(),
                                    call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            op(world, Op::Sub, &deadline, &now).await?,
                                            Val::Float(0.001),
                                        ]),
                                    )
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
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
    })
}

/// `persistence.sqlite._holder:StoreHolder._get_read_conn`
fn store_holder_get_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let warn = locals.take("warn");
        if !(world
            .is_true(&world.get(&this, "_wal_active").await?)
            .await?)
            || world.is_true(&world.get(&this, "read_only").await?).await?
        {
            return Ok(Val::None);
        }
        let scope_1 = world.get(&this, "_read_conns_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let failed_at = world.get(&this, "_read_open_failed_at").await?;
            let backing_off = {
                let first_3 = failed_at.clone();
                if world.is_true(&first_3).await? {
                    Val::Bool(
                        ordered(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &failed_at,
                            )
                            .await?,
                            &world
                                .look_up("persistence.sqlite._holder:_READ_OPEN_RETRY_SECONDS")
                                .await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?,
                    )
                } else {
                    first_3
                }
            };
            if world
                .is_true(&world.get(&this, "_read_conns_closed").await?)
                .await?
                || world.is_true(&backing_off).await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_read_budget").await?,
                        "acquire",
                        Args::new([this.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            if world.is_true(&warn).await? {
                call(
                    world,
                    "persistence.sqlite._holder:note_read_pool_exhausted",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        let mut conn = Val::None;
        let mut done_4 = block(async {
            conn = world
                .call(
                    &this,
                    "_connect_read_only",
                    Args::default().with(
                        "timeout",
                        world
                            .look_up("persistence.sqlite._holder:_READ_BUSY_TIMEOUT_S")
                            .await?,
                    ),
                )
                .await?;
            call(
                world,
                "persistence.sqlite._holder:apply_database_pragmas",
                Args::new([conn.clone()]).with("db_label", text("state.db")),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    if !conn.is_none() {
                        world
                            .call(
                                &this,
                                "_close_conn_logged",
                                Args::new([conn.clone(), text("partially-opened read conn")]),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "_read_budget").await?,
                            "release",
                            Args::default(),
                        )
                        .await?;
                    if !(world
                        .is_instance(&exc, &world.look_up("sqlite3:Error").await?)
                        .await?)
                    {
                        return Err(error_5.clone());
                    }
                    let scope_6 = world.get(&this, "_read_conns_lock").await?;
                    enter(world, &scope_6).await?;
                    let done_7 = block(async {
                        world
                            .set(
                                &this,
                                "_read_open_failed_at",
                                call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_6, done_7).await?;
                    world
                        .call(
                            &world.look_up("persistence.sqlite._holder:logger").await?,
                            "debug",
                            Args::new([
                                text("read-only connection open failed for %s"),
                                world.get(&this, "db_path").await?,
                            ])
                            .with("exc_info", error_5.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._evict_one_idle_read_conn`
fn store_holder_evict_one_idle_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut conn = Val::None;
        let mut done_1 = block(async {
            conn = world
                .call(
                    &world.get(&this, "_read_pool").await?,
                    "get_nowait",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("queue:Empty").await?).await? {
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
        world
            .call(&this, "_close_read_conn", Args::new([conn.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._holder:StoreHolder._close_read_conn`
fn store_holder_close_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let done_1 = block(async {
            world
                .call(
                    &this,
                    "_close_conn_logged",
                    Args::new([conn.clone(), text("read-conn")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(
                    &world.get(&this, "_read_budget").await?,
                    "release",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._checkout_read_conn`
fn store_holder_checkout_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "_wal_active").await?)
            .await?)
            || world.is_true(&world.get(&this, "read_only").await?).await?
        {
            return Ok(Val::None);
        }
        let mut gen_ = world
            .call(
                &world
                    .look_up("persistence.sqlite._holder:_readpool")
                    .await?,
                "slot_generation",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_read_pool").await?,
                        "get_nowait",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("queue:Empty").await?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut conn = world
            .call(
                &this,
                "_get_read_conn",
                Args::default().with("warn", Val::Bool(false)),
            )
            .await?;
        if !conn.is_none() {
            return Ok(conn.clone());
        }
        let mut failed_at = Val::None;
        let mut backing_off = Val::None;
        let mut closed = Val::None;
        let scope_3 = world.get(&this, "_read_conns_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            failed_at = world.get(&this, "_read_open_failed_at").await?;
            backing_off = {
                let first_5 = failed_at.clone();
                if world.is_true(&first_5).await? {
                    Val::Bool(
                        ordered(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &failed_at,
                            )
                            .await?,
                            &world
                                .look_up("persistence.sqlite._holder:_READ_OPEN_RETRY_SECONDS")
                                .await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?,
                    )
                } else {
                    first_5
                }
            };
            closed = world.get(&this, "_read_conns_closed").await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        if world.is_true(&closed).await? || world.is_true(&backing_off).await? {
            return Ok(Val::None);
        }
        let wait_s = if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "_thread_read_conn").await?,
                        text("no_wait"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            Val::Float(0.0)
        } else {
            world
                .get(
                    &world
                        .look_up("persistence.sqlite._holder:_readpool")
                        .await?,
                    "_READ_POOL_WAIT_S",
                )
                .await?
        };
        if (ordered(world, &wait_s, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._holder:_fd_headroom_ok",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            let started = call(world, "time:monotonic", Args::default()).await?;
            let deadline = op(world, Op::Add, &started, &wait_s).await?;
            conn = Val::None;
            let done_6 = block(async {
loop {
let remaining = op(world, Op::Sub, &deadline, &call(world, "time:monotonic", Args::default()).await?).await?;
let notified = world.call(&world.look_up("persistence.sqlite._holder:_readpool").await?, "wait_for_slot_since", Args::new([gen_.clone(), remaining.clone()])).await?;
let scope_7 = world.get(&this, "_read_conns_lock").await?;
enter(world, &scope_7).await?;
let done_8 = block(async {
if world.is_true(&world.get(&this, "_read_conns_closed").await?).await? {
return Ok(Flow::Return(Val::None));
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_7, done_8).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
gen_ = world.call(&world.look_up("persistence.sqlite._holder:_readpool").await?, "slot_generation", Args::default()).await?;
let mut done_9 = block(async {
conn = world.call(&world.get(&this, "_read_pool").await?, "get_nowait", Args::default()).await?;
return Ok(Flow::Return(conn.clone()));
}).await;
if let Err(error_10) = &done_9 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("queue:Empty").await?).await? {
done_9 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_9? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
conn = world.call(&this, "_get_read_conn", Args::default().with("warn", Val::Bool(false))).await?;
if !conn.is_none() {
return Ok(Flow::Return(conn.clone()));
}
let scope_11 = world.get(&this, "_read_conns_lock").await?;
enter(world, &scope_11).await?;
let done_12 = block(async {
failed_at = world.get(&this, "_read_open_failed_at").await?;
backing_off = { let first_13 = failed_at.clone();
if world.is_true(&first_13).await? { Val::Bool(ordered(world, &op(world, Op::Sub, &call(world, "time:monotonic", Args::default()).await?, &failed_at).await?, &world.look_up("persistence.sqlite._holder:_READ_OPEN_RETRY_SECONDS").await?, std::cmp::Ordering::is_lt).await?) } else { first_13 } };
closed = world.get(&this, "_read_conns_closed").await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_11, done_12).await?;
if world.is_true(&closed).await? || world.is_true(&backing_off).await? || !(world.is_true(&call(world, "persistence.sqlite._holder:_fd_headroom_ok", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
if !world.is_true(&notified).await? || (ordered(world, &call(world, "time:monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await?) {
break;
}
}
Ok(Flow::Next)
}).await;
            block(async {
                world
                    .call(
                        &world.get(&this, "_read_budget").await?,
                        "note_wait",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &call(world, "time:monotonic", Args::default()).await?,
                            &started,
                        )
                        .await?])
                        .with("served", Val::Bool(!conn.is_none())),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match done_6? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        call(
            world,
            "persistence.sqlite._holder:note_read_pool_exhausted",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_ctx`
fn store_holder_read_ctx(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reopen = locals.take("reopen");
        let pooled_only = locals.take("pooled_only");
        let pooled_wait = locals.take("pooled_wait");
        world
            .call(
                &this,
                "_read_ctx_gen",
                Args::default()
                    .with("reopen", reopen.clone())
                    .with("pooled_only", pooled_only.clone())
                    .with("pooled_wait", pooled_wait.clone()),
            )
            .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._release_thread_read_conn`
fn store_holder_release_thread_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let depth = op(
            world,
            Op::Sub,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "_thread_read_conn").await?,
                    text("depth"),
                    Val::Int(0),
                ]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        if ordered(world, &depth, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            let new_1 = depth.clone();
            world
                .set(
                    &world.get(&this, "_thread_read_conn").await?,
                    "depth",
                    new_1,
                )
                .await?;
            return Ok(Val::None);
        }
        let conn = call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&this, "_thread_read_conn").await?,
                text("conn"),
                Val::None,
            ]),
        )
        .await?;
        let new_2 = Val::Int(0);
        world
            .set(
                &world.get(&this, "_thread_read_conn").await?,
                "depth",
                new_2,
            )
            .await?;
        let new_3 = Val::None;
        world
            .set(&world.get(&this, "_thread_read_conn").await?, "conn", new_3)
            .await?;
        if conn.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&this, "_read_budget").await?,
                "note_return",
                Args::default(),
            )
            .await?;
        let mut returned = Val::Bool(false);
        let scope_4 = world.get(&this, "_read_conns_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if !(world
                .is_true(&world.get(&this, "_read_conns_closed").await?)
                .await?)
            {
                let mut done_6 = block(async {
                    world
                        .call(
                            &world.get(&this, "_read_pool").await?,
                            "put_nowait",
                            Args::new([conn.clone()]),
                        )
                        .await?;
                    returned = Val::Bool(true);
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.look_up("queue:Full").await?).await? {
                        done_6 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_6?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        if world.is_true(&returned).await? {
            world
                .call(
                    &world.get(&this, "_read_budget").await?,
                    "notify_slot_returned",
                    Args::default(),
                )
                .await?;
        } else {
            world
                .call(&this, "_close_read_conn", Args::new([conn.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_ctx_gen`
fn store_holder_read_ctx_gen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reopen = locals.take("reopen");
        let pooled_only = locals.take("pooled_only");
        let pooled_wait = locals.take("pooled_wait");
        call(
            world,
            "persistence.sqlite._holder:check_storage_io",
            Args::new([text("read")]),
        )
        .await?;
        let pinned = world
            .call(&this, "_pinned_read_conn", Args::default())
            .await?;
        if !pinned.is_none() {
            locals.give(pinned.clone()).await?;
            return Ok(Val::None);
        }
        let active = call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&this, "_thread_read_conn").await?,
                text("conn"),
                Val::None,
            ]),
        )
        .await?;
        if !active.is_none() {
            let new_1 = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "_thread_read_conn").await?,
                        text("depth"),
                        Val::Int(0),
                    ]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            world
                .set(
                    &world.get(&this, "_thread_read_conn").await?,
                    "depth",
                    new_1,
                )
                .await?;
            let done_2 = block(async {
                locals.give(active.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world
                    .call(&this, "_release_thread_read_conn", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            done_2?;
            return Ok(Val::None);
        }
        world
            .call(&this, "_log_reopen_notice", Args::new([text("read")]))
            .await?;
        let mut conn = Val::None;
        if world.is_true(&pooled_only).await? && !world.is_true(&pooled_wait).await? {
            let new_4 = Val::Bool(true);
            world
                .set(
                    &world.get(&this, "_thread_read_conn").await?,
                    "no_wait",
                    new_4,
                )
                .await?;
            let done_5 = block(async {
                conn = world
                    .call(&this, "_checkout_read_conn", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let new_7 = Val::Bool(false);
                world
                    .set(
                        &world.get(&this, "_thread_read_conn").await?,
                        "no_wait",
                        new_7,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            done_5?;
        } else {
            conn = world
                .call(&this, "_checkout_read_conn", Args::default())
                .await?;
        }
        if !conn.is_none() {
            let new_8 = conn.clone();
            world
                .set(&world.get(&this, "_thread_read_conn").await?, "conn", new_8)
                .await?;
            let new_9 = Val::Int(1);
            world
                .set(
                    &world.get(&this, "_thread_read_conn").await?,
                    "depth",
                    new_9,
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_read_budget").await?,
                    "note_borrow",
                    Args::default(),
                )
                .await?;
            let done_10 = block(async {
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world
                    .call(&this, "_release_thread_read_conn", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            done_10?;
            return Ok(Val::None);
        }
        if world.is_true(&pooled_only).await? {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let site = call(
            world,
            "persistence.sqlite._holder:read_site",
            Args::default(),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_lock").await?,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            world
                                .look_up("persistence.sqlite._holder:_READ_WRITER_LOCK_TIMEOUT_S")
                                .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:StoreContention",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str(
                            "database is locked (writer mutex unavailable for a read of ",
                        );
                        shown_12 +=
                            &shown(world, &world.get(&this, "db_path.name").await?, ' ', "")
                                .await?;
                        shown_12.push_str(" after ");
                        shown_12 += &shown(
                            world,
                            &world
                                .look_up("persistence.sqlite._holder:_READ_WRITER_LOCK_TIMEOUT_S")
                                .await?,
                            ' ',
                            "g",
                        )
                        .await?;
                        shown_12.push_str("s)");
                        Val::from(shown_12)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world
            .set(
                &this,
                "_writer_owner",
                Val::tuple([
                    world
                        .get(
                            &call(world, "threading:current_thread", Args::default()).await?,
                            "name",
                        )
                        .await?,
                    site.clone(),
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        let done_13 = block(async {
            if world.get(&this, "_conn").await?.is_none() {
                if !world.is_true(&reopen).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "sqlite3:ProgrammingError",
                            Args::new([{
                                let mut shown_14 = String::new();
                                shown_14.push_str("SessionDB for ");
                                shown_14 +=
                                    &shown(world, &world.get(&this, "db_path").await?, ' ', "")
                                        .await?;
                                shown_14.push_str(" is closed");
                                Val::from(shown_14)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                conn = world
                    .call(
                        &this,
                        "_reopen_after_close_locked",
                        Args::default().with("context", text("read")),
                    )
                    .await?;
            } else {
                conn = world.get(&this, "_conn").await?;
            }
            if !(world.is_true(&world.get(&this, "read_only").await?).await?) {
                world
                    .call(
                        &world.get(&this, "_read_budget").await?,
                        "note_writer_read",
                        Args::default(),
                    )
                    .await?;
            }
            if world
                .is_true(&world.get(&this, "_wal_active").await?)
                .await?
                || world.is_true(&world.get(&this, "read_only").await?).await?
            {
                locals.give(conn.clone()).await?;
                return Ok(Flow::Return(Val::None));
            }
            let previous_ms = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA busy_timeout")]))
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
                        let mut shown_15 = String::new();
                        shown_15.push_str("PRAGMA busy_timeout=");
                        shown_15 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:int",
                                Args::new([op(
                                    world,
                                    Op::Mul,
                                    &world
                                        .look_up("persistence.sqlite._holder:_READ_BUSY_TIMEOUT_S")
                                        .await?,
                                    &Val::Int(1000),
                                )
                                .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_15)
                    }]),
                )
                .await?;
            let done_16 = block(async {
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let scope_18 = call(
                    world,
                    "persistence.sqlite._holder:suppress",
                    Args::new([world.look_up("sqlite3:Error").await?]),
                )
                .await?;
                enter(world, &scope_18).await?;
                let done_19 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_20 = String::new();
                                shown_20.push_str("PRAGMA busy_timeout=");
                                shown_20 += &shown(
                                    world,
                                    &call(world, "builtins:int", Args::new([previous_ms.clone()]))
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_20)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_18, done_19).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_16?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.set(&this, "_writer_owner", Val::None).await?;
            world
                .call(
                    &world.get(&this, "_lock").await?,
                    "release",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_13? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_ctx_with_timeout`
fn store_holder_read_ctx_with_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_s = locals.take("busy_timeout_s");
        let scope_1 = world.call(&this, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let previous_ms = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA busy_timeout")]))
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
                        let mut shown_4 = String::new();
                        shown_4.push_str("PRAGMA busy_timeout=");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:int",
                                Args::new([
                                    op(world, Op::Mul, &busy_timeout_s, &Val::Int(1000)).await?
                                ]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            let done_5 = block(async {
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let scope_7 = call(
                    world,
                    "persistence.sqlite._holder:suppress",
                    Args::new([world.look_up("sqlite3:Error").await?]),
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
                                shown_9.push_str("PRAGMA busy_timeout=");
                                shown_9 += &shown(
                                    world,
                                    &call(world, "builtins:int", Args::new([previous_ms.clone()]))
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_7, done_8).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_5?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._pinned_read_conn`
fn store_holder_pinned_read_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&this, "_snapshot_pins").await?,
                text("conn"),
                Val::None,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._write_generation`
fn store_holder_write_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = world.get(&this, "_conn").await?;
            if conn.is_none() {
                return Ok(Flow::Return(
                    call(world, "builtins:object", Args::default()).await?,
                ));
            }
            return Ok(Flow::Return(Val::tuple([
                conn.clone(),
                world.get(&conn, "total_changes").await?,
                item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("PRAGMA main.data_version")]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
            ])));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.transcript_read_snapshot`
fn store_holder_transcript_read_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let pinned = Shared::of(
            world
                .call(&this.get(), "_pinned_read_conn", Args::default())
                .await?,
        );
        if !pinned.get().is_none() {
            locals.give(call(world, "persistence.sqlite._holder:ReadCheck", Args::new([world.closure("persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>", &[], store_holder_transcript_read_snapshot_lambda, vec![], &[("pinned", &pinned)])]).with("pinned", Val::Bool(true))).await?).await?;
            return Ok(Val::None);
        }
        let scope_1 = world
            .call(
                &this.get(),
                "_read_ctx",
                Args::default().with("pooled_only", Val::Bool(true)),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = Shared::of(entered_3);
if conn.get().is_none() {
let start = Shared::of(world.call(&this.get(), "_write_generation", Args::default()).await?);
locals.give(call(world, "persistence.sqlite._holder:ReadCheck", Args::new([world.closure("persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>", &[], store_holder_transcript_read_snapshot_lambda_2, vec![], &[("self", &this), ("start", &start)])]).with("pinned", Val::Bool(false))).await?).await?;
return Ok(Flow::Return(Val::None));
}
let began = Val::Bool(!(world.is_true(&world.get(&conn.get(), "in_transaction").await?).await?));
if world.is_true(&began).await? {
world.call(&conn.get(), "execute", Args::new([text("BEGIN")])).await?;
}
let new_4 = conn.get();
world.set(&world.get(&this.get(), "_snapshot_pins").await?, "conn", new_4).await?;
let done_5 = block(async {
locals.give(call(world, "persistence.sqlite._holder:ReadCheck", Args::new([world.closure("persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>", &[], store_holder_transcript_read_snapshot_lambda_3, vec![], &[("conn", &conn)])]).with("pinned", Val::Bool(true))).await?).await?;
Ok(Flow::Next)
}).await;
block(async {
let new_7 = Val::None;
world.set(&world.get(&this.get(), "_snapshot_pins").await?, "conn", new_7).await?;
if world.is_true(&began).await? && world.is_true(&world.get(&conn.get(), "in_transaction").await?).await? {
world.call(&conn.get(), "execute", Args::new([text("ROLLBACK")])).await?;
}
Ok(Flow::Next)
}).await?;
done_5?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>`
fn store_holder_transcript_read_snapshot_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pinned = locals.shared("pinned");
        Ok(world.get(&pinned.get(), "in_transaction").await?)
    })
}

/// `persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>`
fn store_holder_transcript_read_snapshot_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let start = locals.shared("start");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&this.get(), "_write_generation", Args::default())
                    .await?,
                &start.get(),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._holder:StoreHolder.transcript_read_snapshot.<locals>.<lambda>`
fn store_holder_transcript_read_snapshot_lambda_3(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        Ok(world.get(&conn.get(), "in_transaction").await?)
    })
}

/// `persistence.sqlite._holder:StoreHolder._log_reopen_notice`
fn store_holder_log_reopen_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let context = locals.take("context");
        if !(world
            .is_true(&world.get(&this, "_reopen_notice").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut pending = Val::None;
        let scope_1 = world.get(&this, "_read_conns_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([world.get(&this, "_reopen_notice").await?, Val::Bool(false)]),
            )
            .await?;
            pending = part_3;
            world.set(&this, "_reopen_notice", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&pending).await? {
            world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("state.db connection for %s was closed while a %s was still in flight — reopening (teardown/worker race, #94736)"), world.get(&this, "db_path").await?, context.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._reopen_after_close_locked`
fn store_holder_reopen_after_close_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let context = locals.take("context");
        if world.is_true(&world.get(&this, "read_only").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "sqlite3:ProgrammingError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("SessionDB for ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "db_path").await?, ' ', "").await?;
                        shown_1.push_str(" was closed (read-only handle); cannot serve a ");
                        shown_1 += &shown(world, &context, ' ', "").await?;
                        shown_1.push_str(" after close()");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&world.get(&this, "_db_corrupt").await?)
            .await?
            && !(world
                .is_true(&world.get(&this, "_db_replaced").await?)
                .await?
                || world
                    .is_true(
                        &world
                            .call(&this, "_db_file_was_replaced", Args::default())
                            .await?,
                    )
                    .await?)
        {
            return Err(raised(world, &world.call(&this, "_corrupt_error", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("state.db connection for ");
shown_2 += &shown(world, &world.get(&this, "db_path").await?, ' ', "").await?;
shown_2.push_str(" is quarantined after structural corruption; refusing to reopen for a ");
shown_2 += &shown(world, &context, ' ', "").await?;
shown_2.push_str(" after close(). ");
Val::from(shown_2) }])).await?).await);
        }
        world
            .call(&this, "_halt_if_db_generation_changed", Args::default())
            .await?;
        world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("state.db connection for %s was closed while a %s was still in flight — reopening (teardown/worker race, #94736)"), world.get(&this, "db_path").await?, context.clone()])).await?;
        let mut conn = Val::None;
        let mut done_3 = block(async {
            conn = world
                .call(&this, "_open_writer_conn", Args::default())
                .await?;
            world.set(&this, "_conn", conn.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
return Err(raised_from(world, &call(world, "sqlite3:OperationalError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("state.db connection was closed while a ");
shown_5 += &shown(world, &context, ' ', "").await?;
shown_5.push_str(" was still in flight (a session-teardown path called close() before this worker finished — #94736) and the automatic reopen failed: ");
shown_5 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_5) }])).await?, &exc).await);
}).await;
            }
        }
        done_3?;
        if world
            .is_true(&world.get(&this, "_wal_active").await?)
            .await?
        {
            world
                .set(
                    &this,
                    "_wal_lock_guard",
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._holder:_lockguard")
                                .await?,
                            "hold",
                            Args::new([world.get(&this, "db_path").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(conn.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._execute_write`
fn store_holder_execute_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        let mut patience_s = locals.take("patience_s");
        call(
            world,
            "persistence.sqlite._holder:check_storage_io",
            Args::new([text("write")]),
        )
        .await?;
        world
            .call(&this, "_log_reopen_notice", Args::new([text("write")]))
            .await?;
        if patience_s.is_none() {
            patience_s = world.get(&this, "_WRITE_PATIENCE_S").await?;
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &patience_s,
        )
        .await?;
        let mut compression_deadline = Val::None;
        let mut ioerr_begin_retried = Val::Bool(false);
        let mut conn = Val::None;
        let mut result = Val::None;
        let mut exc = Val::None;
        let mut err_msg = Val::None;
        loop {
            world
                .call(
                    &this,
                    "_raise_if_db_corrupt",
                    Args::default().with("storage", Val::Bool(true)),
                )
                .await?;
            let mut fn_started = Val::Bool(false);
            let mut done_1 = block(async {
                let scope_2 = call(
                    world,
                    "persistence.sqlite._holder:writer_mutex_until",
                    Args::new([world.get(&this, "_lock").await?, deadline.clone()])
                        .with("db", this.clone())
                        .with(
                            "site",
                            call(
                                world,
                                "persistence.sqlite._holder:write_site",
                                Args::new([fn_.clone()]),
                            )
                            .await?,
                        ),
                )
                .await?;
                enter(world, &scope_2).await?;
                let done_3 = block(async {
                    world
                        .call(&this, "_raise_if_db_replaced", Args::default())
                        .await?;
                    conn = if !world.get(&this, "_conn").await?.is_none() {
                        world.get(&this, "_conn").await?
                    } else {
                        world
                            .call(
                                &this,
                                "_reopen_after_close_locked",
                                Args::default().with("context", text("write")),
                            )
                            .await?
                    };
                    world
                        .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                        .await?;
                    let mut done_4 = block(async {
                        fn_started = Val::Bool(true);
                        result = world
                            .call(&fn_, "__call__", Args::new([conn.clone()]))
                            .await?;
                        world.call(&conn, "commit", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_5) = &done_4 {
                        let error_5 = error_5.clone();
                        if takes(world, &error_5, &world.name("builtins:BaseException")?).await? {
                            done_4 = block(async {
                                let mut done_6 = block(async {
                                    world.call(&conn, "rollback", Args::default()).await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                if let Err(error_7) = &done_6 {
                                    let error_7 = error_7.clone();
                                    if takes(world, &error_7, &world.name("builtins:Exception")?)
                                        .await?
                                    {
                                        done_6 = block(async { Ok(Flow::Next) }).await;
                                    }
                                }
                                done_6?;
                                return Err(error_5.clone());
                            })
                            .await;
                        }
                    }
                    done_4?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_2, done_3).await?;
                let own_8 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_8, "_write_count").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_8, "_write_count", new).await?;
                if equal(
                    world,
                    &op(
                        world,
                        Op::Mod,
                        &world.get(&this, "_write_count").await?,
                        &world.get(&this, "_CHECKPOINT_EVERY_N_WRITES").await?,
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world
                        .call(&this, "_try_wal_checkpoint", Args::default())
                        .await?;
                }
                if equal(
                    world,
                    &op(
                        world,
                        Op::Mod,
                        &world.get(&this, "_write_count").await?,
                        &world.get(&this, "_FTS_MERGE_EVERY_N_WRITES").await?,
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?
                {
                    call(
                        world,
                        "persistence.sqlite._holder:_try_incremental_merge_fts",
                        Args::new([this.clone()]),
                    )
                    .await?;
                }
                return Ok(Flow::Return(result.clone()));
            })
            .await;
            if let Err(error_9) = &done_1 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &world
                        .look_up("persistence.sqlite._holder:WriterMutexTimeout")
                        .await?,
                )
                .await?
                {
                    done_1 = block(async {
                        return Err(error_9.clone());
                    })
                    .await;
                } else if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world
                            .look_up("persistence.sqlite._holder:SessionCompressionInProgressError")
                            .await?,
                        world
                            .look_up("persistence.sqlite._holder:CompressionInProgress")
                            .await?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        if compression_deadline.is_none() {
                            compression_deadline = call(
                                world,
                                "builtins:min",
                                Args::new([
                                    op(
                                        world,
                                        Op::Add,
                                        &call(world, "time:monotonic", Args::default()).await?,
                                        &world.get(&this, "_COMPRESSION_BUSY_WAIT_S").await?,
                                    )
                                    .await?,
                                    deadline.clone(),
                                ]),
                            )
                            .await?;
                        }
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &this,
                                        "_sleep_before_write_retry",
                                        Args::new([
                                            compression_deadline.clone(),
                                            world.get(&this, "_COMPRESSION_BUSY_WAIT_S").await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            return Ok(Flow::Continue);
                        }
                        return Err(error_9.clone());
                    })
                    .await;
                } else if takes(world, &error_9, &world.look_up("sqlite3:Error").await?).await? {
                    exc = Val::from(error_9.clone());
                    done_1 = block(async {
if world.is_true(&call(world, "persistence.sqlite._holder:_is_no_more_rows", Args::new([exc.clone()])).await?).await? && world.is_true(&world.call(&this, "_sleep_before_write_retry", Args::new([deadline.clone(), patience_s.clone()])).await?).await? {
return Ok(Flow::Continue);
}
err_msg = world.call(&call(world, "builtins:str", Args::new([exc.clone()])).await?, "lower", Args::default()).await?;
if world.is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?).await? {
if world.is_true(&call(world, "persistence.sqlite._holder:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await? {
if world.is_true(&world.call(&this, "_sleep_before_write_retry", Args::new([deadline.clone(), patience_s.clone()])).await?).await? {
return Ok(Flow::Continue);
}
call(world, "persistence.sqlite._holder:log_write_lock_holders", Args::new([world.get(&this, "db_path").await?, patience_s.clone()])).await?;
return Err(raised_from(world, &call(world, "sqlite3:OperationalError", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("database is locked (another Hermes process held the state.db write lock for over ");
shown_10 += &shown(world, &patience_s, ' ', ".0f").await?;
shown_10.push_str("s — likely a long maintenance operation such as VACUUM, a large WAL checkpoint, or an older pre-update process; the database itself is healthy)");
Val::from(shown_10) }])).await?, &exc).await);
}
if (contains(world, &err_msg, &world.look_up("persistence.sqlite._holder:_DISK_IO_ERROR_MARKER").await?).await?) && !world.is_true(&fn_started).await? && !world.is_true(&ioerr_begin_retried).await? && world.is_true(&world.call(&this, "_sleep_before_write_retry", Args::new([deadline.clone(), patience_s.clone()])).await?).await? {
ioerr_begin_retried = Val::Bool(true);
return Ok(Flow::Continue);
}
return Err(error_9.clone());
}
if world.is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?).await? {
if (contains(world, &err_msg, &text("not a database")).await?) || world.is_true(&call(world, "persistence.sqlite._holder:is_malformed_db_error", Args::new([exc.clone()])).await?).await? || world.is_true(&call(world, "persistence.sqlite._holder:_is_fts_write_corruption_error", Args::new([exc.clone()])).await?).await? {
let scope_11 = world.get(&this, "_lock").await?;
enter(world, &scope_11).await?;
let done_12 = block(async {
world.call(&this, "_raise_if_db_replaced", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_11, done_12).await?;
}
if world.is_true(&call(world, "persistence.sqlite._holder:_enter_fts_fail_open", Args::new([this.clone(), exc.clone()]).with("deadline", deadline.clone()).with("patience_s", patience_s.clone())).await?).await? {
return Ok(Flow::Continue);
}
if world.is_true(&world.call(&this, "_is_structural_corruption_error", Args::new([exc.clone()])).await?).await? {
world.call(&this, "_halt_db_corrupt", Args::new([exc.clone()])).await?;
}
}
return Err(error_9.clone());
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
        }
    })
}

/// `persistence.sqlite._holder:StoreHolder._write_sql`
fn store_holder_write_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        let many = locals.shared("many");
        let patience_s = locals.take("patience_s");
        let do_ = world.closure(
            "persistence.sqlite._holder:StoreHolder._write_sql.<locals>._do",
            &[],
            store_holder_write_sql_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("many", &many), ("params", &params), ("sql", &sql)],
        );
        world
            .call(
                &this,
                "_execute_write",
                Args::new([do_.clone()]).with("patience_s", patience_s.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._write_sql.<locals>._do`
fn store_holder_write_sql_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let many = locals.shared("many");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        world
            .call(
                &if world.is_true(&many.get()).await? {
                    world.get(&conn, "executemany").await?
                } else {
                    world.get(&conn, "execute").await?
                },
                "__call__",
                Args::new([sql.get(), params.get()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._write_rowcount`
fn store_holder_write_rowcount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        let patience_s = locals.take("patience_s");
        let do_ = world.closure(
            "persistence.sqlite._holder:StoreHolder._write_rowcount.<locals>._do",
            &[],
            store_holder_write_rowcount_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("params", &params), ("sql", &sql)],
        );
        world
            .call(
                &this,
                "_execute_write",
                Args::new([do_.clone()]).with("patience_s", patience_s.clone()),
            )
            .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._write_rowcount.<locals>._do`
fn store_holder_write_rowcount_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        let mut rowcount = world
            .get(
                &world
                    .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                    .await?,
                "rowcount",
            )
            .await?;
        if rowcount.is_none()
            || (ordered(world, &rowcount, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            rowcount = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("SELECT changes()")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
        }
        Ok(rowcount.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_one`
fn store_holder_read_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        world
            .call(
                &this,
                "_read_retrying_ioerr",
                Args::new([world.closure(
                    "persistence.sqlite._holder:StoreHolder._read_one.<locals>.<lambda>",
                    &[],
                    store_holder_read_one_lambda,
                    vec![Param {
                        name: "conn",
                        kind: "",
                        default: None,
                    }],
                    &[("params", &params), ("sql", &sql)],
                )]),
            )
            .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_one.<locals>.<lambda>`
fn store_holder_read_one_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        Ok(world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?)
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_all`
fn store_holder_read_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        world
            .call(
                &this,
                "_read_retrying_ioerr",
                Args::new([world.closure(
                    "persistence.sqlite._holder:StoreHolder._read_all.<locals>.<lambda>",
                    &[],
                    store_holder_read_all_lambda,
                    vec![Param {
                        name: "conn",
                        kind: "",
                        default: None,
                    }],
                    &[("params", &params), ("sql", &sql)],
                )]),
            )
            .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_all.<locals>.<lambda>`
fn store_holder_read_all_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        Ok(world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?)
    })
}

/// `persistence.sqlite._holder:StoreHolder._read_retrying_ioerr`
fn store_holder_read_retrying_ioerr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        let mut conn = Val::None;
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
                        .look_up("persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_ATTEMPTS")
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
                let scope_4 = world.call(&this, "_read_ctx", Args::default()).await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    conn = entered_6;
                    return Ok(Flow::Return(
                        world
                            .call(&fn_, "__call__", Args::new([conn.clone()]))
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
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_7.clone());
                    done_3 = block(async {
                        if (ordered(
                            world,
                            &attempt,
                            &world
                                .look_up(
                                    "persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_ATTEMPTS",
                                )
                                .await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                            || (!contains(
                                world,
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([exc.clone()]))
                                            .await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                &world
                                    .look_up("persistence.sqlite._holder:_DISK_IO_ERROR_MARKER")
                                    .await?,
                            )
                            .await?)
                        {
                            call(
                                world,
                                "persistence.sqlite._holder:note_storage_error",
                                Args::new([world.get(&this, "db_path").await?, exc.clone()]),
                            )
                            .await?;
                            return Err(error_7.clone());
                        }
                        call(
                            world,
                            "time:sleep",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite._holder:_READ_ONLY_IOERR_RETRY_BACKOFF_S",
                                )
                                .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(
                    world,
                    &error_7,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_7.clone());
                    done_3 = block(async {
                        call(
                            world,
                            "persistence.sqlite._holder:note_storage_error",
                            Args::new([world.get(&this, "db_path").await?, exc.clone()]),
                        )
                        .await?;
                        return Err(error_7.clone());
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AssertionError",
                Args::new([text(
                    "_read_retrying_ioerr exhausted retries without returning or raising",
                )]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite._holder:StoreHolder._ensure_db_file_generation`
fn store_holder_ensure_db_file_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "read_only").await?).await?
            || (world.get(&this, "_conn").await?.is_none())
        {
            return Ok(Val::None);
        }
        let mut token = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let mut done_1 = block(async {
let scope_2 = world.get(&this, "_lock").await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
let mut row = world.call(&world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("SELECT value FROM state_meta WHERE key = ?"), Val::tuple([world.look_up("persistence.sqlite._holder:_STATE_DB_GENERATION_KEY").await?])])).await?, "fetchone", Args::default()).await?;
if !(world.is_true(&row).await? && world.is_true(&item(world, &row, &Val::Int(0)).await?).await?) {
world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("INSERT OR IGNORE INTO state_meta (key, value) VALUES (?, ?)"), Val::tuple([world.look_up("persistence.sqlite._holder:_STATE_DB_GENERATION_KEY").await?, token.clone()])])).await?;
row = world.call(&world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("SELECT value FROM state_meta WHERE key = ?"), Val::tuple([world.look_up("persistence.sqlite._holder:_STATE_DB_GENERATION_KEY").await?])])).await?, "fetchone", Args::default()).await?;
}
if world.is_true(&row).await? && world.is_true(&item(world, &row, &Val::Int(0)).await?).await? {
token = call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?;
}
let pragma_row = world.call(&world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("PRAGMA application_id")])).await?, "fetchone", Args::default()).await?;
let mut current = if world.is_true(&pragma_row).await? { call(world, "builtins:int", Args::new([{ let first_4 = item(world, &pragma_row, &Val::Int(0)).await?;
if world.is_true(&first_4).await? { first_4 } else { Val::Int(0) } }])).await? } else { Val::Int(0) };
if equal(world, &current, &Val::Int(0)).await? {
current = { let first_5 = op(world, Op::And, &call(world, "builtins:int", Args::new([item(world, &token, &slice(world, Val::None, Val::Int(8), Val::None).await?).await?, Val::Int(16)])).await?, &Val::Int(2_147_483_647)).await?;
if world.is_true(&first_5).await? { first_5 } else { Val::Int(1) } };
world.call(&world.get(&this, "_conn").await?, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("PRAGMA application_id=");
shown_6 += &shown(world, &current, ' ', "").await?;
Val::from(shown_6) }])).await?;
}
world.set(&this, "_db_file_application_id", current.clone()).await?;
let mut done_7 = block(async {
world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_8) = &done_7 {
let error_8 = error_8.clone();
if takes(world, &error_8, &world.look_up("sqlite3:Error").await?).await? {
done_7 = block(async {

Ok(Flow::Next)
}).await;
}
}
done_7?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_9.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._holder:logger").await?,
                            "debug",
                            Args::new([text("state.db generation stamp skipped: %s"), exc.clone()]),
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

/// `persistence.sqlite._holder:StoreHolder._record_db_file_identity`
fn store_holder_record_db_file_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_db_file_identity",
                call(
                    world,
                    "persistence.sqlite._holder:_stat_db_file_identity",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_db_sidecar_identity",
                call(
                    world,
                    "persistence.sqlite._holder:_stat_sqlite_sidecar_identity",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
            )
            .await?;
        let disk_id = if world.is_true(&world.get(&this, "read_only").await?).await? {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite._holder:_read_sqlite_application_id",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?
        };
        if world.is_true(&disk_id).await? {
            world
                .set(&this, "_db_file_application_id", disk_id.clone())
                .await?;
        } else if (!world.get(&this, "_conn").await?.is_none())
            && !(world
                .is_true(&world.get(&this, "_db_file_application_id").await?)
                .await?)
        {
            let mut pragma_row = Val::None;
            let mut done_1 = block(async {
                pragma_row = world
                    .call(
                        &this,
                        "_read_one",
                        Args::new([text("PRAGMA application_id")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                    done_1 = block(async {
                        pragma_row = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            if world.is_true(&pragma_row).await?
                && world
                    .is_true(&item(world, &pragma_row, &Val::Int(0)).await?)
                    .await?
            {
                world
                    .set(
                        &this,
                        "_db_file_application_id",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &pragma_row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._db_file_was_replaced`
fn store_holder_db_file_was_replaced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let recorded = world.get(&this, "_db_file_identity").await?;
        if !recorded.is_none()
            && (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:_stat_db_file_identity",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
                &recorded,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let recorded_app = call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = world.get(&this, "_db_file_application_id").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if !world.is_true(&recorded_app).await? {
            return Ok(Val::Bool(false));
        }
        let disk_app = call(
            world,
            "persistence.sqlite._holder:_read_sqlite_application_id",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_2 = disk_app.clone();
                if world.is_true(&first_2).await? {
                    Val::Bool(!equal(world, &disk_app, &recorded_app).await?)
                } else {
                    first_2
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._wal_generation_was_lost`
fn store_holder_wal_generation_was_lost(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let recorded = {
            let first_1 = world.get(&this, "_db_sidecar_identity").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let base = call(
            world,
            "os:fspath",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        if world.is_true(&recorded).await? {
            return Ok(Val::Bool({
                let mut found_2 = false;
                let mut each_4 = Each::of(
                    world,
                    &world.call(&recorded, "items", Args::default()).await?,
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let suffix = part_6;
                    let ident = part_7;
                    if !equal(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._holder:_stat_db_file_identity",
                            Args::new([call(
                                world,
                                "persistence.sqlite._holder:Path",
                                Args::new([op(world, Op::Add, &base, &suffix).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                        &ident,
                    )
                    .await?
                    {
                        found_2 = true;
                        break 'search_3;
                    }
                }
                found_2
            }));
        }
        if !(world
            .is_true(&world.get(&this, "_wal_active").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?
        {
            let watched = call(
                world,
                "persistence.sqlite._holder:_watched_sqlite_sidecar_paths",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?;
            let mut done_8 = block(async {
                let mut each_9 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._holder:_proc_fd_targets",
                        Args::new([call(world, "os:getpid", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let target = part_11;
                    let fd_path = part_12;
                    let canonical = world
                        .call(
                            &world
                                .look_up("persistence.sqlite._holder:_state_holders")
                                .await?,
                            "canonical_sqlite_path",
                            Args::new([target.clone()]),
                        )
                        .await?;
                    if (contains(world, &target, &text(" (deleted)")).await?)
                        && (contains(world, &watched, &canonical).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._holder:_fd_is_truly_unlinked",
                                    Args::new([
                                        fd_path.clone(),
                                        item(world, &watched, &canonical).await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_8 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
                    done_8 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let current_identity = call(
            world,
            "persistence.sqlite._holder:_stat_sqlite_sidecar_identity",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await?;
        if world.is_true(&current_identity).await? {
            world
                .set(&this, "_db_sidecar_identity", current_identity.clone())
                .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite._holder:StoreHolder._halt_if_db_generation_changed`
fn store_holder_halt_if_db_generation_changed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_db_replaced").await?)
            .await?
            || world
                .is_true(
                    &world
                        .call(&this, "_db_file_was_replaced", Args::default())
                        .await?,
                )
                .await?
        {
            world.set(&this, "_db_replaced", Val::Bool(true)).await?;
            world
                .call(&this, "_disable_close_time_checkpoint", Args::default())
                .await?;
            world
                .call(
                    &world.look_up("persistence.sqlite._holder:logger").await?,
                    "error",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_STATE_DB_REPLACED_MSG")
                        .await?]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:StateDbReplacedError",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_STATE_DB_REPLACED_MSG")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&world.get(&this, "_db_wal_generation_lost").await?)
            .await?
            || world
                .is_true(
                    &world
                        .call(&this, "_wal_generation_was_lost", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .set(&this, "_db_wal_generation_lost", Val::Bool(true))
                .await?;
            world
                .call(&this, "_disable_close_time_checkpoint", Args::default())
                .await?;
            let mut done_1 = block(async {
                world
                    .call(
                        &this,
                        "_capture_retired_generation",
                        Args::new([text("halt")]),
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
                    &world
                        .look_up("persistence.sqlite._holder:RetiredGenerationCaptureError")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "error", Args::new([text("Could not capture the retired WAL generation of %s at halt: %s. close() retries the capture and refuses to settle without it."), world.get(&this, "db_path").await?, exc.clone()])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            done_1?;
            world
                .call(
                    &world.look_up("persistence.sqlite._holder:logger").await?,
                    "error",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_DELETED_WAL_GENERATION_MSG")
                        .await?]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:DeletedWalGenerationError",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_DELETED_WAL_GENERATION_MSG")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._capture_retired_generation`
fn store_holder_capture_retired_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let trigger = locals.take("trigger");
        let mut artifact = Val::None;
        let scope_1 = world.get(&this, "_retired_capture_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world
                .get(&this, "_retired_generation_capture")
                .await?
                .is_none()
            {
                return Ok(Flow::Return(
                    world.get(&this, "_retired_generation_capture").await?,
                ));
            }
            artifact = call(
                world,
                "persistence.sqlite._holder:capture_retired_wal_generation",
                Args::new([world.get(&this, "db_path").await?])
                    .with(
                        "sidecar_identity",
                        call(
                            world,
                            "builtins:dict",
                            Args::new([{
                                let first_3 = world.get(&this, "_db_sidecar_identity").await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    NewDict::default().done()
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with("trigger", trigger.clone()),
            )
            .await?;
            world
                .set(&this, "_retired_generation_capture", artifact.clone())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("Captured the retired WAL generation of %s at %s to %s; read its manifest.json before deciding whether those frames belong on top of the file now at the path."), world.get(&this, "db_path").await?, trigger.clone(), artifact.clone()])).await?;
        Ok(artifact.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._raise_if_db_replaced`
fn store_holder_raise_if_db_replaced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_db_replaced").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:StateDbReplacedError",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_STATE_DB_REPLACED_MSG")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&world.get(&this, "_db_wal_generation_lost").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:DeletedWalGenerationError",
                    Args::new([world
                        .look_up("persistence.sqlite._holder:_DELETED_WAL_GENERATION_MSG")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&this, "_halt_if_db_generation_changed", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._is_structural_corruption_error`
fn store_holder_is_structural_corruption_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_3 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        !(world
                            .is_instance(
                                &exc,
                                &world
                                    .look_up("persistence.sqlite._holder:StateDbCorruptError")
                                    .await?,
                            )
                            .await?),
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(!(world.is_true(&call(world, "persistence.sqlite._holder:_is_fts_write_corruption_error", Args::new([exc.clone()])).await?).await?));
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &call(
                                            world,
                                            "persistence.sqlite._holder:classify_persistence_error",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                        &text("corrupt"),
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `persistence.sqlite._holder:StoreHolder._corrupt_error`
fn store_holder_corrupt_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        call(
            world,
            "persistence.sqlite._holder:StateDbCorruptError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite._holder:_STATE_DB_CORRUPT_MSG")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" (cause: ");
                shown_1 += &shown(
                    world,
                    &world.get(&this, "_db_corrupt_reason").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._halt_db_corrupt`
fn store_holder_halt_db_corrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let exc = locals.take("exc");
        world.set(&this, "_db_corrupt", Val::Bool(true)).await?;
        world
            .set(
                &this,
                "_db_corrupt_reason",
                call(world, "builtins:str", Args::new([exc.clone()])).await?,
            )
            .await?;
        call(
            world,
            "persistence.sqlite._holder:mark_storage_corrupt",
            Args::new([world.get(&this, "db_path").await?, exc.clone()]),
        )
        .await?;
        world
            .call(&this, "_disable_close_time_checkpoint", Args::default())
            .await?;
        world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "error", Args::new([text("state.db %s reported structural corruption outside the FTS indexes (%s); quarantining this handle: no further writes, no automatic reopen, no explicit WAL checkpoint at close. Stop the gateway and run `hermes sessions recover --source %s --inspect-only`."), world.get(&this, "db_path").await?, exc.clone(), world.get(&this, "db_path").await?])).await?;
        let err = world.call(&this, "_corrupt_error", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("sqlite_errorcode"), text("sqlite_errorname")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attr = thing_2;
            if !call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), attr.clone(), Val::None]),
            )
            .await?
            .is_none()
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        err.clone(),
                        attr.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([exc.clone(), attr.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
        }
        return Err(raised_from(world, &err, &exc).await);
    })
}

/// `persistence.sqlite._holder:StoreHolder._disable_close_time_checkpoint`
fn store_holder_disable_close_time_checkpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let flag = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("sqlite3").await?,
                text("SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE"),
                Val::None,
            ]),
        )
        .await?;
        let conn = world.get(&this, "_conn").await?;
        let setconfig = call(
            world,
            "builtins:getattr",
            Args::new([conn.clone(), text("setconfig"), Val::None]),
        )
        .await?;
        if flag.is_none() || setconfig.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            world
                .call(
                    &setconfig,
                    "__call__",
                    Args::new([flag.clone(), Val::Bool(true)]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "error", Args::new([text("Could not disable SQLite's close-time checkpoint on the quarantined handle for %s; closing it may checkpoint retired frames over the newer generation."), world.get(&this, "db_path").await?]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._holder:StoreHolder._pin_connection`
fn store_holder_pin_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        if !(world
            .is_true(&world.get(&this, "_connection_pinned").await?)
            .await?)
            && (!world.get(&this, "_retire_connection").await?.is_none())
        {
            world
                .call(&this, "_retire_connection", Args::new([conn.clone()]))
                .await?;
            world
                .set(&this, "_connection_pinned", Val::Bool(true))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._settle_lost_generation_locked`
fn store_holder_settle_lost_generation_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(&this, "_db_wal_generation_lost", Val::Bool(true))
            .await?;
        let retire_without_close = Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&this, "_disable_close_time_checkpoint", Args::default())
                        .await?,
                )
                .await?)
                && (!world.get(&this, "_retire_connection").await?.is_none()),
        );
        let mut artifact = Val::None;
        let mut done_1 = block(async {
            artifact = world
                .call(
                    &this,
                    "_capture_retired_generation",
                    Args::new([text("close")]),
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
                &world
                    .look_up("persistence.sqlite._holder:RetiredGenerationCaptureError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
if world.is_true(&retire_without_close).await? {
world.call(&this, "_pin_connection", Args::new([world.get(&this, "_conn").await?])).await?;
}
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "error", Args::new([text("Could not capture the retired WAL generation of %s at close: %s. The handle stays open and close() retries the capture; those frames are NOT yet preserved."), world.get(&this, "db_path").await?, exc.clone()])).await?;
return Err(error_2.clone());
}).await;
            }
        }
        done_1?;
        world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("Skipping the close-time WAL checkpoint for %s: this handle's WAL/SHM generation was deleted or replaced; the retired generation is captured at %s. Stop the other writers before reopening and inspect the capture before deciding its disposition."), world.get(&this, "db_path").await?, artifact.clone()])).await?;
        if world.is_true(&retire_without_close).await? {
            world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("Retaining the quarantined connection for %s unclosed: this runtime cannot switch off SQLite's close-time checkpoint."), world.get(&this, "db_path").await?])).await?;
        }
        Ok(retire_without_close.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder._raise_if_db_corrupt`
fn store_holder_raise_if_db_corrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let storage = locals.take("storage");
        if world
            .is_true(&world.get(&this, "_db_corrupt").await?)
            .await?
        {
            return Err(raised(
                world,
                &world.call(&this, "_corrupt_error", Args::default()).await?,
            )
            .await);
        }
        if world.is_true(&storage).await?
            && (equal(
                world,
                &call(
                    world,
                    "persistence.sqlite._holder:storage_state",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
                &world
                    .look_up("persistence.sqlite._holder:STORAGE_CORRUPT")
                    .await?,
            )
            .await?)
        {
            world.call(&this, "_halt_db_corrupt", Args::new([call(world, "sqlite3:DatabaseError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("database disk image is malformed (reported earlier in this process: ");
shown_1 += &shown(world, &call(world, "persistence.sqlite._holder:storage_corrupt_reason", Args::new([world.get(&this, "db_path").await?])).await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }])).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._sleep_before_write_retry`
fn store_holder_sleep_before_write_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let deadline = locals.take("deadline");
        let patience_s = locals.take("patience_s");
        let now = call(world, "time:monotonic", Args::default()).await?;
        if ordered(world, &now, &deadline, std::cmp::Ordering::is_ge).await? {
            return Ok(Val::Bool(false));
        }
        let slow = Val::Bool(
            ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &op(world, Op::Sub, &deadline, &patience_s).await?,
                )
                .await?,
                &world.get(&this, "_WRITE_RETRY_SLOW_AFTER_S").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        );
        let jitter = call(
            world,
            "random:uniform",
            Args::default()
                .all(
                    &if world.is_true(&slow).await? {
                        Val::tuple([
                            world.get(&this, "_WRITE_RETRY_SLOW_MIN_S").await?,
                            world.get(&this, "_WRITE_RETRY_SLOW_MAX_S").await?,
                        ])
                    } else {
                        Val::tuple([
                            world.get(&this, "_WRITE_RETRY_MIN_S").await?,
                            world.get(&this, "_WRITE_RETRY_MAX_S").await?,
                        ])
                    },
                    world,
                )
                .await?,
        )
        .await?;
        call(
            world,
            "time:sleep",
            Args::new([call(
                world,
                "builtins:min",
                Args::new([
                    jitter.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            op(world, Op::Sub, &deadline, &now).await?,
                            Val::Float(0.001),
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._holder:StoreHolder._foreign_state_db_holders`
fn store_holder_foreign_state_db_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite._holder:_foreign_state_db_holders",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._quarantine_reason`
fn store_holder_quarantine_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_db_corrupt").await?)
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("structural corruption (");
                shown_1 += &shown(
                    world,
                    &world.get(&this, "_db_corrupt_reason").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            });
        }
        if world
            .is_true(&world.get(&this, "_db_replaced").await?)
            .await?
        {
            return Ok(text("a replaced state.db file"));
        }
        if world
            .is_true(&world.get(&this, "_db_wal_generation_lost").await?)
            .await?
        {
            return Ok(text("a deleted WAL generation (split-brain)"));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._try_wal_checkpoint`
fn store_holder_try_wal_checkpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world
            .call(&this, "_quarantine_reason", Args::default())
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let acquired = world
            .call(
                &world.get(&this, "_lock").await?,
                "acquire",
                Args::default().with(
                    "timeout",
                    world
                        .look_up("persistence.sqlite._holder:_CHECKPOINT_LOCK_TIMEOUT_S")
                        .await?,
                ),
            )
            .await?;
        if !world.is_true(&acquired).await? {
            world
                .call(
                    &world.look_up("persistence.sqlite._holder:logger").await?,
                    "debug",
                    Args::new([text(
                        "WAL checkpoint (PASSIVE) skipped: the writer mutex stayed busy",
                    )]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            if world.get(&this, "_conn").await?.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            if world
                .is_true(&world.get(&this, "_wal_lock_guard").await?)
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._holder:_lockguard")
                            .await?,
                        "hold",
                        Args::new([
                            world.get(&this, "db_path").await?,
                            world.get(&this, "_wal_lock_guard").await?,
                        ]),
                    )
                    .await?;
            }
            let damage = call(
                world,
                "persistence.sqlite._holder:_wal_header_damage",
                Args::new([world.get(&this, "db_path").await?]),
            )
            .await?;
            if !damage.is_none() {
                world
                    .call(
                        &world.look_up("persistence.sqlite._holder:logger").await?,
                        "warning",
                        Args::new([
                            text("WAL checkpoint (PASSIVE) skipped for %s: %s"),
                            world.get(&this, "db_path").await?,
                            damage.clone(),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let result = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_conn").await?,
                            "execute",
                            Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world.is_true(&result).await?
                && (ordered(
                    world,
                    &item(world, &result, &Val::Int(1)).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("persistence.sqlite._holder:logger").await?,
                        "debug",
                        Args::new([
                            text("WAL checkpoint: %d/%d pages checkpointed"),
                            item(world, &result, &Val::Int(2)).await?,
                            item(world, &result, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._holder:logger").await?,
                            "warning",
                            Args::new([text("WAL checkpoint (PASSIVE) failed: %s"), exc.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world
                .call(
                    &world.get(&this, "_lock").await?,
                    "release",
                    Args::default(),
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

/// `persistence.sqlite._holder:StoreHolder.__enter__`
fn store_holder_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let this = locals.take("self");
        Ok(this.clone())
    })
}

/// `persistence.sqlite._holder:StoreHolder.__exit__`
fn store_holder_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "close", Args::default()).await?;
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite._holder:StoreHolder.close`
fn store_holder_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_shared_registry_owned").await?)
            .await?
        {
            let release = world
                .look_up("persistence.sqlite._registry:release")
                .await?;
            world
                .call(&release, "__call__", Args::new([this.clone()]))
                .await?;
            return Ok(Val::None);
        }
        world
            .call(&this, "_stop_token_writer", Args::default())
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([world.get(&this, "_token_atexit_hook").await?, Val::None]),
        )
        .await?;
        let hook = part_1;
        world.set(&this, "_token_atexit_hook", part_2).await?;
        if !hook.is_none() {
            call(world, "atexit:unregister", Args::new([hook.clone()])).await?;
        }
        let scope_3 = world.get(&this, "_read_conns_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world
                .set(&this, "_read_conns_closed", Val::Bool(true))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        world
            .call(
                &world.get(&this, "_read_budget").await?,
                "notify_slot_returned",
                Args::default(),
            )
            .await?;
        while world
            .is_true(
                &world
                    .call(&this, "_evict_one_idle_read_conn", Args::default())
                    .await?,
            )
            .await?
        {}
        let scope_5 = world.get(&this, "_lock").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
if world.is_true(&world.get(&this, "_conn").await?).await? {
let generation_lost = { let first_9 = Val::Bool(!(world.is_true(&world.get(&this, "read_only").await?).await?));
if world.is_true(&first_9).await? { { let first_8 = world.get(&this, "_db_wal_generation_lost").await?;
if world.is_true(&first_8).await? { first_8 } else { { let first_7 = call(world, "builtins:bool", Args::new([world.get(&this, "_db_sidecar_identity").await?])).await?;
if world.is_true(&first_7).await? { world.call(&this, "_wal_generation_was_lost", Args::default()).await? } else { first_7 } } } } } else { first_9 } };
let mut retire_without_close = { let first_10 = generation_lost.clone();
if world.is_true(&first_10).await? { world.call(&this, "_settle_lost_generation_locked", Args::default()).await? } else { first_10 } };
let mut quarantine_reason = if world.is_true(&generation_lost).await? { Val::None } else { world.call(&this, "_quarantine_reason", Args::default()).await? };
if quarantine_reason.is_none() && !world.is_true(&generation_lost).await? && !(world.is_true(&world.get(&this, "read_only").await?).await?) {
quarantine_reason = call(world, "persistence.sqlite._holder:_wal_header_damage", Args::new([world.get(&this, "db_path").await?])).await?;
if !quarantine_reason.is_none() {
world.call(&this, "_disable_close_time_checkpoint", Args::default()).await?;
}
}
if !quarantine_reason.is_none() && !(world.is_true(&call(world, "persistence.sqlite._holder:_close_time_checkpoint_configurable", Args::default()).await?).await?) && (!world.get(&this, "_retire_connection").await?.is_none()) {
retire_without_close = Val::Bool(true);
}
if !quarantine_reason.is_none() {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("Skipping the close-time WAL checkpoint for %s: this handle observed %s. Take a snapshot of state.db, -wal and -shm before restarting, then run `hermes sessions recover --source %s --inspect-only`."), world.get(&this, "db_path").await?, quarantine_reason.clone(), world.get(&this, "db_path").await?])).await?;
} else if !(world.is_true(&world.get(&this, "read_only").await?).await?) && !world.is_true(&generation_lost).await? {
let mut done_11 = block(async {
world.call(&world.get(&this, "_conn").await?, "execute", Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_12) = &done_11 {
let error_12 = error_12.clone();
if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
let exc = Val::from(error_12.clone());
done_11 = block(async {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "debug", Args::new([text("WAL checkpoint (PASSIVE) at close failed: %s"), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
done_11?;
}
world.call(&world.look_up("persistence.sqlite._holder:_lockguard").await?, "release", Args::new([world.get(&this, "_wal_lock_guard").await?])).await?;
if world.is_true(&retire_without_close).await? {
world.call(&this, "_pin_connection", Args::new([world.get(&this, "_conn").await?])).await?;
world.set(&this, "_conn", Val::None).await?;
}
else {
let [part_13, part_14] = unpack(world, &Val::tuple([world.get(&this, "_conn").await?, Val::None])).await?;
let conn = part_13;
world.set(&this, "_conn", part_14).await?;
world.call(&this, "_close_connection_quietly", Args::new([conn.clone()])).await?;
world.set(&this, "_db_sidecar_identity", NewDict::default().done()).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_5, done_6).await?;
        world
            .call(
                &world.get(&this, "_read_budget").await?,
                "unregister",
                Args::new([this.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.__del__`
fn store_holder_del(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world
            .call(
                &world.get(&this, "__dict__").await?,
                "get",
                Args::new([text("_conn")]),
            )
            .await?
            .is_none()
        {
            let mut done_1 = block(async {
                world.call(&this, "close", Args::default()).await?;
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
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.get_meta`
fn store_holder_get_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut row = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = if !world.get(&this, "_conn").await?.is_none() {
                world.get(&this, "_conn").await?
            } else {
                world
                    .call(
                        &this,
                        "_reopen_after_close_locked",
                        Args::default().with("context", text("meta read")),
                    )
                    .await?
            };
            row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key = ?"),
                                Val::tuple([key.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite._holder:StoreHolder.set_meta`
fn store_holder_set_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let value = locals.take("value");
        let cursor = locals.take("cursor");
        let sql = text(
            "INSERT INTO state_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        );
        if !cursor.is_none() {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([sql.clone(), Val::tuple([key.clone(), value.clone()])]),
                )
                .await?;
        } else {
            world
                .call(
                    &this,
                    "_write_sql",
                    Args::new([sql.clone(), Val::tuple([key.clone(), value.clone()])]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.replace_meta`
fn store_holder_replace_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let expected = locals.take("expected");
        let value = locals.take("value");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &this,
                        "_write_rowcount",
                        Args::new([
                            text("UPDATE state_meta SET value = ? WHERE key = ? AND value = ?"),
                            Val::tuple([value.clone(), key.clone(), expected.clone()]),
                        ]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._holder:StoreHolder.list_meta_prefix`
fn store_holder_list_meta_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        if !world.is_true(&prefix).await? {
            return Ok(list(vec![]));
        }
        let ranges = call(
            world,
            "persistence.sqlite._holder:key_prefix_ranges_casefold",
            Args::new([prefix.clone()]),
        )
        .await?;
        let params = Val::tuple([op(
            world,
            Op::Add,
            &call(
                world,
                "persistence.sqlite._holder:_escape_like",
                Args::new([prefix.clone()]),
            )
            .await?,
            &text("%"),
        )
        .await?]);
        let mut rows = Val::None;
        if !world.is_true(&ranges).await? {
            rows = world
                .call(
                    &this,
                    "_read_all",
                    Args::new([
                        text("SELECT key, value FROM state_meta WHERE key LIKE ? ESCAPE '\\'"),
                        params.clone(),
                    ]),
                )
                .await?;
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(Val::tuple([
                        item(world, &row, &Val::Int(0)).await?,
                        item(world, &row, &Val::Int(1)).await?,
                    ]));
                }
                all_1
            }));
        }
        let bounds = world
            .call(
                &text(" OR "),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &ranges).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let _unused = thing_6;
                        all_4.push(text("(key >= ? AND key < ?)"));
                    }
                    all_4
                })]),
            )
            .await?;
        rows = world.call(&this, "_read_all", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT rowid, key, value FROM state_meta WHERE key LIKE ? ESCAPE '\\' AND ("), &bounds).await?, &text(")")).await?, Val::tuple({ let mut all_7 = Vec::new();
all_7.extend(world.items(&params).await?);
all_7.extend(world.items(&world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &ranges).await?;
while let Some(thing_10) = each_9.next(world).await? {
let pair = thing_10;
let mut each_11 = Each::of(world, &pair).await?;
while let Some(thing_12) = each_11.next(world).await? {
let bound = thing_12;
all_8.push(bound.clone());
}
}
all_8 })).await?).await?);
all_7 })])).await?;
        world
            .call(
                &rows,
                "sort",
                Args::default().with(
                    "key",
                    world.closure(
                        "persistence.sqlite._holder:StoreHolder.list_meta_prefix.<locals>.<lambda>",
                        &[],
                        store_holder_list_meta_prefix_lambda,
                        vec![Param {
                            name: "row",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?;
        Ok(list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &rows).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let row = thing_15;
                all_13.push(Val::tuple([
                    item(world, &row, &Val::Int(1)).await?,
                    item(world, &row, &Val::Int(2)).await?,
                ]));
            }
            all_13
        }))
    })
}

/// `persistence.sqlite._holder:StoreHolder.list_meta_prefix.<locals>.<lambda>`
fn store_holder_list_meta_prefix_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(item(world, &row, &Val::Int(0)).await?)
    })
}

/// `persistence.sqlite._holder:StoreHolder.queue_token_counts`
fn store_holder_queue_token_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let kwargs = locals.take("kwargs");
        if world
            .look_up("persistence.sqlite._holder:_token_delta_applier")
            .await?
            .is_none()
        {
            let _sqlitebackend = world.look_up("persistence.sqlite:SQLiteBackend").await?;
        }
        let mut writer_stopped = Val::None;
        let scope_1 = world.get(&this, "_token_queue_cond").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let mut thread = world.get(&this, "_token_writer_thread").await?;
let writer_alive = { let first_3 = Val::Bool(!thread.is_none());
if world.is_true(&first_3).await? { world.call(&thread, "is_alive", Args::default()).await? } else { first_3 } };
writer_stopped = { let first_4 = world.get(&this, "_token_writer_stop").await?;
if world.is_true(&first_4).await? { Val::Bool(!world.is_true(&writer_alive).await?) } else { first_4 } };
if !world.is_true(&writer_stopped).await? {
world.call(&world.get(&this, "_token_queue").await?, "append", Args::new([Val::tuple([session_id.clone(), kwargs.clone()])])).await?;
if !world.is_true(&writer_alive).await? {
thread = call(world, "threading:Thread", Args::default().with("target", world.get(&this, "_token_writer_loop").await?).with("name", text("session-db-token-writer")).with("daemon", Val::Bool(true))).await?;
world.set(&this, "_token_writer_thread", thread.clone()).await?;
world.call(&thread, "start", Args::default()).await?;
if world.get(&this, "_token_atexit_hook").await?.is_none() {
let self_ref = Shared::of(call(world, "weakref:ref", Args::new([this.clone()])).await?);
let drain_at_exit = world.closure("persistence.sqlite._holder:StoreHolder.queue_token_counts.<locals>._drain_at_exit", &[], store_holder_queue_token_counts_drain_at_exit, vec![], &[("self_ref", &self_ref)]);
world.set(&this, "_token_atexit_hook", drain_at_exit.clone()).await?;
call(world, "atexit:register", Args::new([drain_at_exit.clone()])).await?;
}
}
world.call(&world.get(&this, "_token_queue_cond").await?, "notify_all", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&writer_stopped).await? {
            call(
                world,
                "persistence.sqlite._holder:_apply_token_delta",
                Args::new([this.clone(), session_id.clone(), kwargs.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder.queue_token_counts.<locals>._drain_at_exit`
fn store_holder_queue_token_counts_drain_at_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let self_ref = locals.shared("self_ref");
        let db = world
            .call(&self_ref.get(), "__call__", Args::default())
            .await?;
        if !db.is_none() {
            world
                .call(&db, "_drain_token_queue_at_exit", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._apply_claimed_batch`
fn store_holder_apply_claimed_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let batch = locals.take("batch");
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_apply_token_batch", Args::new([batch.clone()]))
                    .await?,
            ));
        })
        .await;
        block(async {
            let scope_3 = world.get(&this, "_token_queue_cond").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .set(&this, "_token_writer_busy", Val::Bool(false))
                    .await?;
                world
                    .call(
                        &world.get(&this, "_token_queue_cond").await?,
                        "notify_all",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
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

/// `persistence.sqlite._holder:StoreHolder.flush_token_counts`
fn store_holder_flush_token_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        if !(world
            .is_true(&world.get(&this, "_token_queue").await?)
            .await?)
            && !(world
                .is_true(&world.get(&this, "_token_writer_busy").await?)
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut batch = Val::None;
        let scope_1 = world.get(&this, "_token_queue_cond").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let deadline = op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout,
            )
            .await?;
            while world
                .is_true(&world.get(&this, "_token_queue").await?)
                .await?
                || world
                    .is_true(&world.get(&this, "_token_writer_busy").await?)
                    .await?
            {
                let thread = world.get(&this, "_token_writer_thread").await?;
                if (thread.is_none()
                    || !(world
                        .is_true(&world.call(&thread, "is_alive", Args::default()).await?)
                        .await?))
                    && !(world
                        .is_true(&world.get(&this, "_token_writer_busy").await?)
                        .await?)
                {
                    world
                        .set(&this, "_token_writer_busy", Val::Bool(true))
                        .await?;
                    batch = call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&this, "_token_queue").await?]),
                    )
                    .await?;
                    world
                        .call(
                            &world.get(&this, "_token_queue").await?,
                            "clear",
                            Args::default(),
                        )
                        .await?;
                    break;
                }
                let remaining = op(
                    world,
                    Op::Sub,
                    &deadline,
                    &call(world, "time:monotonic", Args::default()).await?,
                )
                .await?;
                if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world
                    .call(
                        &world.get(&this, "_token_queue_cond").await?,
                        "wait",
                        Args::new([remaining.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&batch).await? {
            return world
                .call(&this, "_apply_claimed_batch", Args::new([batch.clone()]))
                .await;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._holder:StoreHolder.flush_for_read`
fn store_holder_flush_for_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            call(world, "asyncio:get_running_loop", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&this, "flush_token_counts", Args::default())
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
        world
            .call(
                &this,
                "flush_token_counts",
                Args::default().with("timeout", Val::Float(0.0)),
            )
            .await
    })
}

/// `persistence.sqlite._holder:StoreHolder._token_writer_loop`
fn store_holder_token_writer_loop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut idle_deadline = Val::None;
        let mut remaining = Val::None;
        let mut batch = Val::None;
        loop {
            let scope_1 = world.get(&this, "_token_queue_cond").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                idle_deadline = op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &world.get(&this, "_TOKEN_WRITER_IDLE_SECONDS").await?,
                )
                .await?;
                while !(world
                    .is_true(&world.get(&this, "_token_queue").await?)
                    .await?)
                    && !(world
                        .is_true(&world.get(&this, "_token_writer_stop").await?)
                        .await?)
                {
                    remaining = op(
                        world,
                        Op::Sub,
                        &idle_deadline,
                        &call(world, "time:monotonic", Args::default()).await?,
                    )
                    .await?;
                    if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                        world.set(&this, "_token_writer_thread", Val::None).await?;
                        return Ok(Flow::Return(Val::None));
                    }
                    world
                        .call(
                            &world.get(&this, "_token_queue_cond").await?,
                            "wait",
                            Args::new([remaining.clone()]),
                        )
                        .await?;
                }
                if !(world
                    .is_true(&world.get(&this, "_token_queue").await?)
                    .await?)
                {
                    world.set(&this, "_token_writer_thread", Val::None).await?;
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .set(&this, "_token_writer_busy", Val::Bool(true))
                    .await?;
                batch = call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "_token_queue").await?]),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "_token_queue").await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            world
                .call(&this, "_apply_claimed_batch", Args::new([batch.clone()]))
                .await?;
        }
    })
}

/// `persistence.sqlite._holder:StoreHolder._apply_token_batch`
fn store_holder_apply_token_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let batch = locals.take("batch");
        let mut coalesced = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            coalesced = world
                .call(&this, "_coalesce_token_deltas", Args::new([batch.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("async token accounting: coalesce failed, applying raw batch: %s"), exc.clone()])).await?;
coalesced = batch.clone();
Ok(Flow::Next)
}).await;
            }
        }
        done_1?;
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([coalesced.clone()])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let index = part_5;
            let [part_7, part_8] = unpack(world, &part_6).await?;
            let session_id = part_7;
            let kwargs = part_8;
            let mut done_9 = block(async {
                call(
                    world,
                    "persistence.sqlite._holder:_apply_token_delta",
                    Args::new([this.clone(), session_id.clone(), kwargs.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &world
                        .look_up("persistence.sqlite._holder:WriterMutexTimeout")
                        .await?,
                )
                .await?
                {
                    done_9 = block(async {
let scope_11 = world.get(&this, "_token_queue_cond").await?;
enter(world, &scope_11).await?;
let done_12 = block(async {
world.call(&world.get(&this, "_token_queue").await?, "extendleft", Args::new([call(world, "builtins:reversed", Args::new([item(world, &coalesced, &slice(world, index.clone(), Val::None, Val::None).await?).await?])).await?])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_11, done_12).await?;
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "debug", Args::new([text("async token accounting: writer mutex busy; %d delta(s) requeued"), op(world, Op::Sub, &call(world, "builtins:len", Args::new([coalesced.clone()])).await?, &index).await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
                } else if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_10.clone());
                    done_9 = block(async {
                        world
                            .call(
                                &world.look_up("persistence.sqlite._holder:logger").await?,
                                "warning",
                                Args::new([
                                    text("async token accounting: apply failed (session=%s): %s"),
                                    session_id.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._holder:StoreHolder._coalesce_token_deltas`
fn store_holder_coalesce_token_deltas(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let batch = locals.take("batch");
        let groups = list(vec![]);
        let mut merged = Val::None;
        let mut f = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(world, &batch).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let session_id = part_3;
            let kwargs = part_4;
            let mut key = Val::None;
            if !(world
                .is_true(
                    &world
                        .call(&kwargs, "get", Args::new([text("absolute")]))
                        .await?,
                )
                .await?)
            {
                key = Val::tuple({
                    let mut all_5 = Vec::new();
                    all_5.push(session_id.clone());
                    all_5.extend(
                        world
                            .items(
                                &world
                                    .iterator(&list({
                                        let mut all_6 = Vec::new();
                                        let mut each_7 = Each::of(
                                            world,
                                            &world.get(&this, "_TOKEN_DELTA_ROUTE_FIELDS").await?,
                                        )
                                        .await?;
                                        while let Some(thing_8) = each_7.next(world).await? {
                                            let f_2 = thing_8;
                                            all_6.push(
                                                world
                                                    .call(&kwargs, "get", Args::new([f_2.clone()]))
                                                    .await?,
                                            );
                                        }
                                        all_6
                                    }))
                                    .await?,
                            )
                            .await?,
                    );
                    all_5
                });
            }
            if world.is_true(&groups).await?
                && !key.is_none()
                && (equal(
                    world,
                    &item(
                        world,
                        &item(world, &groups, &Val::Int(-1)).await?,
                        &Val::Int(0),
                    )
                    .await?,
                    &key,
                )
                .await?)
            {
                merged = item(
                    world,
                    &item(world, &groups, &Val::Int(-1)).await?,
                    &Val::Int(2),
                )
                .await?;
                let mut each_9 =
                    Each::of(world, &world.get(&this, "_TOKEN_DELTA_SUM_FIELDS").await?).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    f = thing_10;
                    put_item(
                        world,
                        &merged,
                        &f,
                        op(
                            world,
                            Op::Add,
                            &world
                                .call(&merged, "get", Args::new([f.clone(), Val::Int(0)]))
                                .await?,
                            &world
                                .call(&kwargs, "get", Args::new([f.clone(), Val::Int(0)]))
                                .await?,
                        )
                        .await?,
                    )
                    .await?;
                }
                let mut each_11 =
                    Each::of(world, &world.get(&this, "_TOKEN_DELTA_COST_FIELDS").await?).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    f = thing_12;
                    value = world.call(&kwargs, "get", Args::new([f.clone()])).await?;
                    if !value.is_none() {
                        put_item(
                            world,
                            &merged,
                            &f,
                            op(
                                world,
                                Op::Add,
                                &{
                                    let first_13 =
                                        world.call(&merged, "get", Args::new([f.clone()])).await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
                                    } else {
                                        Val::Float(0.0)
                                    }
                                },
                                &value,
                            )
                            .await?,
                        )
                        .await?;
                    }
                }
            } else {
                world
                    .call(
                        &groups,
                        "append",
                        Args::new([Val::tuple([
                            key.clone(),
                            session_id.clone(),
                            call(world, "builtins:dict", Args::new([kwargs.clone()])).await?,
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(world, &groups).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18, part_19] = unpack(world, &thing_16).await?;
                let _unused = part_17;
                let sid = part_18;
                let kw = part_19;
                all_14.push(Val::tuple([sid.clone(), kw.clone()]));
            }
            all_14
        }))
    })
}

/// `persistence.sqlite._holder:StoreHolder._stop_token_writer`
fn store_holder_stop_token_writer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let join_timeout = locals.take("join_timeout");
        let mut thread = Val::None;
        let scope_1 = world.get(&this, "_token_queue_cond").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .set(&this, "_token_writer_stop", Val::Bool(true))
                .await?;
            world
                .call(
                    &world.get(&this, "_token_queue_cond").await?,
                    "notify_all",
                    Args::default(),
                )
                .await?;
            thread = world.get(&this, "_token_writer_thread").await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !thread.is_none()
            && world
                .is_true(&world.call(&thread, "is_alive", Args::default()).await?)
                .await?
        {
            world
                .call(
                    &thread,
                    "join",
                    Args::default().with("timeout", join_timeout.clone()),
                )
                .await?;
            if world
                .is_true(&world.call(&thread, "is_alive", Args::default()).await?)
                .await?
            {
                world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("async token accounting: writer did not stop within %.0fs; %d queued delta(s) not persisted"), join_timeout.clone(), call(world, "builtins:len", Args::new([world.get(&this, "_token_queue").await?])).await?])).await?;
                return Ok(Val::None);
            }
        }
        let mut batch = Val::None;
        let scope_3 = world.get(&this, "_token_queue_cond").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
let deadline = op(world, Op::Add, &call(world, "time:monotonic", Args::default()).await?, &join_timeout).await?;
while world.is_true(&world.get(&this, "_token_writer_busy").await?).await? {
let remaining = op(world, Op::Sub, &deadline, &call(world, "time:monotonic", Args::default()).await?).await?;
if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
world.call(&world.look_up("persistence.sqlite._holder:logger").await?, "warning", Args::new([text("async token accounting: concurrent drain did not finish within %.0fs; %d queued delta(s) not persisted"), join_timeout.clone(), call(world, "builtins:len", Args::new([world.get(&this, "_token_queue").await?])).await?])).await?;
return Ok(Flow::Return(Val::None));
}
world.call(&world.get(&this, "_token_queue_cond").await?, "wait", Args::new([remaining.clone()])).await?;
}
batch = call(world, "builtins:list", Args::new([world.get(&this, "_token_queue").await?])).await?;
if world.is_true(&batch).await? {
world.set(&this, "_token_writer_busy", Val::Bool(true)).await?;
world.call(&world.get(&this, "_token_queue").await?, "clear", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&batch).await? {
            while !(world
                .is_true(
                    &world
                        .call(&this, "_apply_claimed_batch", Args::new([batch.clone()]))
                        .await?,
                )
                .await?)
            {
                let scope_5 = world.get(&this, "_token_queue_cond").await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    if world
                        .is_true(&world.get(&this, "_token_writer_busy").await?)
                        .await?
                        || !(world
                            .is_true(&world.get(&this, "_token_queue").await?)
                            .await?)
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    world
                        .set(&this, "_token_writer_busy", Val::Bool(true))
                        .await?;
                    batch = call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&this, "_token_queue").await?]),
                    )
                    .await?;
                    world
                        .call(
                            &world.get(&this, "_token_queue").await?,
                            "clear",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._holder:StoreHolder._drain_token_queue_at_exit`
fn store_holder_drain_token_queue_at_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_stop_token_writer", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._holder:_ensure_test_isolation",
        ensure_test_isolation
    ),
    code!(
        "persistence.sqlite._holder:_secure_state_db_files",
        secure_state_db_files
    ),
    code!(
        "persistence.sqlite._holder:_close_time_checkpoint_configurable",
        close_time_checkpoint_configurable
    ),
    code!(
        "persistence.sqlite._holder:_wal_header_damage",
        wal_header_damage
    ),
    code!(
        "persistence.sqlite._holder:_foreign_state_db_holders",
        foreign_state_db_holders
    ),
    code!(
        "persistence.sqlite._holder:set_token_delta_applier",
        set_token_delta_applier
    ),
    code!(
        "persistence.sqlite._holder:_apply_token_delta",
        apply_token_delta
    ),
    code!(
        "persistence.sqlite._holder:ReadHolder._read_ctx",
        read_holder_read_ctx
    ),
    code!(
        "persistence.sqlite._holder:ReadHolder._read_one",
        read_holder_read_one
    ),
    code!(
        "persistence.sqlite._holder:ReadHolder._read_all",
        read_holder_read_all
    ),
    code!(
        "persistence.sqlite._holder:ReadHolder.flush_token_counts",
        read_holder_flush_token_counts
    ),
    code!(
        "persistence.sqlite._holder:ReadHolder.flush_for_read",
        read_holder_flush_for_read
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._store_system_prompt",
        store_holder_store_system_prompt
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._close_connection_quietly",
        store_holder_close_connection_quietly
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._close_conn_logged",
        store_holder_close_conn_logged
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.__init__",
        store_holder_init
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._open_writer",
        store_holder_open_writer
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._open_read_only",
        store_holder_open_read_only
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._connect_read_only",
        store_holder_connect_read_only
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._handle_quarantine_if_invalid",
        store_holder_handle_quarantine_if_invalid
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._open_writer_conn",
        store_holder_open_writer_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._connect_and_init",
        store_holder_connect_and_init
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._connect_and_init_with_lock_patience",
        store_holder_connect_and_init_with_lock_patience
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._get_read_conn",
        store_holder_get_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._evict_one_idle_read_conn",
        store_holder_evict_one_idle_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._close_read_conn",
        store_holder_close_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._checkout_read_conn",
        store_holder_checkout_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_ctx",
        store_holder_read_ctx
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._release_thread_read_conn",
        store_holder_release_thread_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_ctx_gen",
        store_holder_read_ctx_gen
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_ctx_with_timeout",
        store_holder_read_ctx_with_timeout
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._pinned_read_conn",
        store_holder_pinned_read_conn
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._write_generation",
        store_holder_write_generation
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.transcript_read_snapshot",
        store_holder_transcript_read_snapshot
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._log_reopen_notice",
        store_holder_log_reopen_notice
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._reopen_after_close_locked",
        store_holder_reopen_after_close_locked
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._execute_write",
        store_holder_execute_write
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._write_sql",
        store_holder_write_sql
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._write_sql.<locals>._do",
        store_holder_write_sql_do
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._write_rowcount",
        store_holder_write_rowcount
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._write_rowcount.<locals>._do",
        store_holder_write_rowcount_do
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_one",
        store_holder_read_one
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_one.<locals>.<lambda>",
        store_holder_read_one_lambda
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_all",
        store_holder_read_all
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_all.<locals>.<lambda>",
        store_holder_read_all_lambda
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._read_retrying_ioerr",
        store_holder_read_retrying_ioerr
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._ensure_db_file_generation",
        store_holder_ensure_db_file_generation
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._record_db_file_identity",
        store_holder_record_db_file_identity
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._db_file_was_replaced",
        store_holder_db_file_was_replaced
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._wal_generation_was_lost",
        store_holder_wal_generation_was_lost
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._halt_if_db_generation_changed",
        store_holder_halt_if_db_generation_changed
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._capture_retired_generation",
        store_holder_capture_retired_generation
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._raise_if_db_replaced",
        store_holder_raise_if_db_replaced
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._is_structural_corruption_error",
        store_holder_is_structural_corruption_error
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._corrupt_error",
        store_holder_corrupt_error
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._halt_db_corrupt",
        store_holder_halt_db_corrupt
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._disable_close_time_checkpoint",
        store_holder_disable_close_time_checkpoint
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._pin_connection",
        store_holder_pin_connection
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._settle_lost_generation_locked",
        store_holder_settle_lost_generation_locked
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._raise_if_db_corrupt",
        store_holder_raise_if_db_corrupt
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._sleep_before_write_retry",
        store_holder_sleep_before_write_retry
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._foreign_state_db_holders",
        store_holder_foreign_state_db_holders
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._quarantine_reason",
        store_holder_quarantine_reason
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._try_wal_checkpoint",
        store_holder_try_wal_checkpoint
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.__enter__",
        store_holder_enter
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.__exit__",
        store_holder_exit
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.close",
        store_holder_close
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.__del__",
        store_holder_del
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.get_meta",
        store_holder_get_meta
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.set_meta",
        store_holder_set_meta
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.replace_meta",
        store_holder_replace_meta
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.list_meta_prefix",
        store_holder_list_meta_prefix
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.list_meta_prefix.<locals>.<lambda>",
        store_holder_list_meta_prefix_lambda
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.queue_token_counts",
        store_holder_queue_token_counts
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.queue_token_counts.<locals>._drain_at_exit",
        store_holder_queue_token_counts_drain_at_exit
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._apply_claimed_batch",
        store_holder_apply_claimed_batch
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.flush_token_counts",
        store_holder_flush_token_counts
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder.flush_for_read",
        store_holder_flush_for_read
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._token_writer_loop",
        store_holder_token_writer_loop
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._apply_token_batch",
        store_holder_apply_token_batch
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._coalesce_token_deltas",
        store_holder_coalesce_token_deltas
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._stop_token_writer",
        store_holder_stop_token_writer
    ),
    code!(
        "persistence.sqlite._holder:StoreHolder._drain_token_queue_at_exit",
        store_holder_drain_token_queue_at_exit
    ),
];
