//! `persistence.sqlite._state.dbfile` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.dbfile:_prepare_connection_retirement`
fn prepare_connection_retirement(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = text(
            "Writable SessionDB on a Python without sqlite3 setconfig (< 3.12) requires CPython with ctypes support to retain a quarantined SQLite connection through interpreter shutdown.",
        );
        if !equal(
            world,
            &world.look_up("sys:implementation.name").await?,
            &text("cpython"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:RuntimeError", Args::new([message.clone()])).await?,
            )
            .await);
        }
        let mut retain = Val::None;
        let mut done_1 = block(async {
            let ctypes = world.look_up("ctypes").await?;
            retain = item(
                world,
                &world.get(&ctypes, "pythonapi").await?,
                &text("Py_IncRef"),
            )
            .await?;
            world
                .set(
                    &retain,
                    "argtypes",
                    Val::tuple([world.get(&ctypes, "py_object").await?]),
                )
                .await?;
            world.set(&retain, "restype", Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(world, "builtins:RuntimeError", Args::new([message.clone()])).await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(retain.clone())
    })
}

/// `persistence.sqlite._state.dbfile:_is_operator_store_link`
fn is_operator_store_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let link = locals.take("link");
        let link_st = locals.take("link_st");
        let mut target_st = Val::None;
        let mut done_1 = block(async {
            target_st = call(world, "os:stat", Args::new([link.clone()])).await?;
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
        let uid = call(world, "os:geteuid", Args::default()).await?;
        Ok(Val::Bool(
            (equal(world, &world.get(&link_st, "st_uid").await?, &uid).await?)
                && (equal(world, &world.get(&target_st, "st_uid").await?, &uid).await?),
        ))
    })
}

/// `persistence.sqlite._state.dbfile:refuse_planted_state_db_link`
fn refuse_planted_state_db_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:lstat", Args::new([path.clone()])).await?;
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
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
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._state.dbfile:_is_operator_store_link",
                        Args::new([path.clone(), st.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:_chmod_pinned_inode`
fn chmod_pinned_inode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mode = locals.take("mode");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("O_PATH")]),
                )
                .await?,
            )
            .await?
        {
            let fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &world.look_up("os:O_PATH").await?,
                            &world.look_up("os:O_NOFOLLOW").await?,
                        )
                        .await?,
                        &world.look_up("os:O_CLOEXEC").await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let done_1 = block(async {
                let st_mode = world
                    .get(
                        &call(world, "os:fstat", Args::new([fd.clone()])).await?,
                        "st_mode",
                    )
                    .await?;
                if world
                    .is_true(&call(world, "stat:S_ISLNK", Args::new([st_mode.clone()])).await?)
                    .await?
                {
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
                    .is_true(&call(world, "stat:S_ISREG", Args::new([st_mode.clone()])).await?)
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                let mut done_2 = block(async {
                    call(
                        world,
                        "os:chmod",
                        Args::new([
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str("/proc/self/fd/");
                                shown_3 += &shown(world, &fd, ' ', "").await?;
                                Val::from(shown_3)
                            },
                            mode.clone(),
                        ]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_2 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                        done_2 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.dbfile:logger")
                                        .await?,
                                    "debug",
                                    Args::new([
                                        text("state db: /proc unavailable; not tightening %s"),
                                        path.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_2?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        } else {
            call(
                world,
                "os:chmod",
                Args::new([path.clone(), mode.clone()]).with("follow_symlinks", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:_pread_db_range`
fn pread_db_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let offset = locals.take("offset");
        let length = locals.take("length");
        let is_windows = world
            .look_up("persistence.sqlite._state.repair:_IS_WINDOWS")
            .await?;
        if world.is_true(&is_windows).await? {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let scope_3 = world
                    .call(&db_path, "open", Args::new([text("rb")]))
                    .await?;
                let entered_5 = enter(world, &scope_3).await?;
                let done_4 = block(async {
                    let handle = entered_5;
                    world
                        .call(&handle, "seek", Args::new([offset.clone()]))
                        .await?;
                    return Ok(Flow::Return(
                        world
                            .call(&handle, "read", Args::new([length.clone()]))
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
            return Ok(Val::None);
        }
        let key = call(world, "builtins:str", Args::new([db_path.clone()])).await?;
        let mut st = Val::None;
        let mut done_6 = block(async {
            st = call(world, "os:stat", Args::new([db_path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let scope_8 = world
            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
            .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
let mut cached = world.call(&world.look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS").await?, "get", Args::new([key.clone()])).await?;
if !cached.is_none() && (!equal(world, &Val::tuple([item(world, &cached, &Val::Int(1)).await?, item(world, &cached, &Val::Int(2)).await?]), &Val::tuple([world.get(&st, "st_dev").await?, world.get(&st, "st_ino").await?])).await?) {
world.call(&world.look_up("persistence.sqlite._state.dbfile:_RETIRED_HEADER_PROBE_FDS").await?, "append", Args::new([item(world, &world.call(&world.look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS").await?, "pop", Args::new([key.clone()])).await?, &Val::Int(0)).await?])).await?;
cached = Val::None;
}
if cached.is_none() {
let mut fd = Val::None;
let mut done_10 = block(async {
fd = call(world, "os:open", Args::new([db_path.clone(), world.look_up("os:O_RDONLY").await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_10 {
let error_11 = error_11.clone();
if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
done_10 = block(async {
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_10? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let mut fst = Val::None;
let mut done_12 = block(async {
fst = call(world, "os:fstat", Args::new([fd.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_13) = &done_12 {
let error_13 = error_13.clone();
if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
done_12 = block(async {
world.call(&world.look_up("persistence.sqlite._state.dbfile:_RETIRED_HEADER_PROBE_FDS").await?, "append", Args::new([fd.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_12? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let value_14 = Val::tuple([fd.clone(), world.get(&fst, "st_dev").await?, world.get(&fst, "st_ino").await?]);
cached = value_14.clone();
let new_15 = value_14.clone();
put_item(world, &world.look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS").await?, &key, new_15).await?;
}
let scope_16 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_16).await?;
let done_17 = block(async {
return Ok(Flow::Return(call(world, "os:pread", Args::new([item(world, &cached, &Val::Int(0)).await?, length.clone(), offset.clone()])).await?));
}).await;
match leave(world, &scope_16, done_17).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:header_probes_under`
fn header_probes_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut entries = Val::None;
        let scope_1 = world
            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entries = call(
                world,
                "builtins:dict",
                Args::new([world
                    .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS")
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world.call(&entries, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let entry = part_7;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._state.dbfile:path_is_under",
                            Args::new([
                                call(
                                    world,
                                    "persistence.sqlite._state.dbfile:Path",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                                root.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                new_3.put(key.clone(), entry.clone());
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite._state.dbfile:inodes_with_other_descriptors`
fn inodes_with_other_descriptors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identities = locals.take("identities");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
                            .await?,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            world
                                .look_up(
                                    "persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK_TIMEOUT",
                                )
                                .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.dbfile:logger")
                        .await?,
                    "debug",
                    Args::new([
                        text(
                            "header-probe scan skipped: probe lock busy for %.2fs, closing nothing",
                        ),
                        world
                            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK_TIMEOUT")
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut probe_fds = Val::None;
        let done_1 = block(async {
            probe_fds = set(world, {
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let entry = thing_4;
                    all_2.push(item(world, &entry, &Val::Int(0)).await?);
                }
                all_2
            })
            .await?;
            world
                .call(
                    &probe_fds,
                    "update",
                    Args::new([world
                        .look_up("persistence.sqlite._state.dbfile:_RETIRED_HEADER_PROBE_FDS")
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
                        .await?,
                    "release",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        let descriptors = call(
            world,
            "persistence.sqlite._state.dbfile:own_descriptors",
            Args::default(),
        )
        .await?;
        if descriptors.is_none() {
            return Ok(Val::None);
        }
        set(world, {
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &descriptors).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let fd = part_9;
                let ident = part_10;
                if !((!contains(world, &probe_fds, &fd).await?)
                    && (contains(world, &identities, &ident).await?))
                {
                    continue;
                }
                all_6.push(ident.clone());
            }
            all_6
        })
        .await
    })
}

/// `persistence.sqlite._state.dbfile:close_header_probe_if_unchanged`
fn close_header_probe_if_unchanged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let expected = locals.take("expected");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
                            .await?,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            world
                                .look_up(
                                    "persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK_TIMEOUT",
                                )
                                .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            world.call(&world.look_up("persistence.sqlite._state.dbfile:logger").await?, "debug", Args::new([text("header probe of %s kept: probe lock busy for %.2fs, the next sweep retries"), key.clone(), world.look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK_TIMEOUT").await?])).await?;
            return Ok(Val::Bool(false));
        }
        let done_1 = block(async {
            if !equal(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS")
                            .await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?,
                &expected,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            remove_item(
                world,
                &world
                    .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_FDS")
                    .await?,
                &key,
            )
            .await?;
            let scope_2 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                call(
                    world,
                    "os:close",
                    Args::new([item(world, &expected, &Val::Int(0)).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.dbfile:_HEADER_PROBE_LOCK")
                        .await?,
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
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._state.dbfile:_pread_db_header`
fn pread_db_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let length = locals.take("length");
        call(
            world,
            "persistence.sqlite._state.dbfile:_pread_db_range",
            Args::new([db_path.clone(), Val::Int(0), length.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._state.dbfile:_read_sqlite_application_id`
fn read_sqlite_application_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let state_db_application_id_offset = world
            .look_up("persistence.sqlite._state.errors:_STATE_DB_APPLICATION_ID_OFFSET")
            .await?;
        let end = op(
            world,
            Op::Add,
            &state_db_application_id_offset,
            &Val::Int(4),
        )
        .await?;
        let header = call(
            world,
            "persistence.sqlite._state.dbfile:_pread_db_header",
            Args::new([db_path.clone(), end.clone()]),
        )
        .await?;
        if header.is_none()
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([header.clone()])).await?,
                &end,
                std::cmp::Ordering::is_lt,
            )
            .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &header,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?,
                &Val::from(vec![
                    83, 81, 76, 105, 116, 101, 32, 102, 111, 114, 109, 97, 116, 32, 51, 0,
                ]),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:int",
            Args::new([item(
                world,
                &call(
                    world,
                    "struct:unpack",
                    Args::new([
                        text(">I"),
                        item(
                            world,
                            &header,
                            &slice(
                                world,
                                state_db_application_id_offset.clone(),
                                end.clone(),
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.dbfile:_stat_sqlite_sidecar_identity`
fn stat_sqlite_sidecar_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let base = call(world, "os:fspath", Args::new([db_path.clone()])).await?;
        let idents = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &Val::tuple([text("-wal"), text("-shm")])).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let suffix = thing_3;
                new_1.put(
                    suffix.clone(),
                    call(
                        world,
                        "persistence.sqlite._state.dbfile:_stat_db_file_identity",
                        Args::new([call(
                            world,
                            "persistence.sqlite._state.dbfile:Path",
                            Args::new([op(world, Op::Add, &base, &suffix).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 =
                Each::of(world, &world.call(&idents, "items", Args::default()).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let suffix = part_7;
                let ident = part_8;
                if !!ident.is_none() {
                    continue;
                }
                new_4.put(suffix.clone(), ident.clone());
            }
            new_4.done()
        })
    })
}

/// `persistence.sqlite._state.dbfile:_watched_sqlite_sidecar_paths`
fn watched_sqlite_sidecar_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let literal_base = call(
            world,
            "posixpath:abspath",
            Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
        )
        .await?;
        let literal = Val::tuple([
            op(world, Op::Add, &literal_base, &text("-wal")).await?,
            op(world, Op::Add, &literal_base, &text("-shm")).await?,
        ]);
        let watched = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &literal).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                new_1.put(
                    call(
                        world,
                        "persistence.sqlite._state.dbfile:canonical_sqlite_path",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    path.clone(),
                );
            }
            new_1.done()
        };
        let resolved_bases = Val::tuple([
            call(
                world,
                "posixpath:join",
                Args::new([
                    call(
                        world,
                        "posixpath:realpath",
                        Args::new([call(
                            world,
                            "posixpath:dirname",
                            Args::new([literal_base.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    call(
                        world,
                        "posixpath:basename",
                        Args::new([literal_base.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?,
            call(
                world,
                "posixpath:realpath",
                Args::new([literal_base.clone()]),
            )
            .await?,
        ]);
        let mut suffix = Val::None;
        let mut each_4 = Each::of(world, &resolved_bases).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let base = thing_5;
            let mut each_6 = Each::of(world, &Val::tuple([text("-wal"), text("-shm")])).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                suffix = thing_7;
                world
                    .call(
                        &watched,
                        "setdefault",
                        Args::new([
                            call(
                                world,
                                "persistence.sqlite._state.dbfile:canonical_sqlite_path",
                                Args::new([op(world, Op::Add, &base, &suffix).await?]),
                            )
                            .await?,
                            op(world, Op::Add, &base, &suffix).await?,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(watched.clone())
    })
}

/// `persistence.sqlite._state.dbfile:_identity_is_truly_unlinked`
fn identity_is_truly_unlinked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let watched_path = locals.take("watched_path");
        let mut watched_stat = Val::None;
        let mut done_1 = block(async {
            watched_stat = call(world, "os:stat", Args::new([watched_path.clone()])).await?;
            Ok(Flow::Next)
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            !equal(
                world,
                &identity,
                &Val::tuple([
                    world.get(&watched_stat, "st_dev").await?,
                    world.get(&watched_stat, "st_ino").await?,
                ]),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._state.dbfile:_fd_is_truly_unlinked`
fn fd_is_truly_unlinked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd_path = locals.take("fd_path");
        let watched_path = locals.take("watched_path");
        let mut fd_stat = Val::None;
        let mut done_1 = block(async {
            fd_stat = call(world, "os:stat", Args::new([fd_path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if contains(
                        world,
                        &Val::tuple([
                            world.look_up("errno:ENOENT").await?,
                            world.look_up("errno:ESRCH").await?,
                        ]),
                        &world.get(&exc, "errno").await?,
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "persistence.sqlite._state.dbfile:_identity_is_truly_unlinked",
            Args::new([
                Val::tuple([
                    world.get(&fd_stat, "st_dev").await?,
                    world.get(&fd_stat, "st_ino").await?,
                ]),
                watched_path.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._state.dbfile:_iter_proc_fd_targets`
fn iter_proc_fd_targets(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut fds = Val::None;
        let mut fd = Val::None;
        let mut fd_path = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "os:listdir", Args::new([text("/proc")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid_str = thing_2;
            if !(world
                .is_true(&world.call(&pid_str, "isdigit", Args::default()).await?)
                .await?)
            {
                continue;
            }
            let fd_dir = {
                let mut shown_3 = String::new();
                shown_3.push_str("/proc/");
                shown_3 += &shown(world, &pid_str, ' ', "").await?;
                shown_3.push_str("/fd");
                Val::from(shown_3)
            };
            let mut done_4 = block(async {
                fds = call(world, "os:listdir", Args::new([fd_dir.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_4 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let mut each_6 = Each::of(world, &fds).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                fd = thing_7;
                let scope_8 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    fd_path = {
                        let mut shown_10 = String::new();
                        shown_10 += &shown(world, &fd_dir, ' ', "").await?;
                        shown_10.push_str("/");
                        shown_10 += &shown(world, &fd, ' ', "").await?;
                        Val::from(shown_10)
                    };
                    locals
                        .give(Val::tuple([
                            call(world, "builtins:int", Args::new([pid_str.clone()])).await?,
                            call(world, "os:readlink", Args::new([fd_path.clone()])).await?,
                            fd_path.clone(),
                        ]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_8, done_9).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:_iter_darwin_sidecar_holders`
fn iter_darwin_sidecar_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let base = call(
            world,
            "posixpath:realpath",
            Args::new([call(
                world,
                "posixpath:abspath",
                Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
            )
            .await?]),
        )
        .await?;
        let watched = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    op(world, Op::Add, &base, &text("-wal")).await?,
                    op(world, Op::Add, &base, &text("-shm")).await?,
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                new_1.put(
                    world.call(&path, "casefold", Args::default()).await?,
                    path.clone(),
                );
            }
            new_1.done()
        };
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.dbfile:darwinfds")
                    .await?,
                "scan_sidecar_holders",
                Args::new([
                    db_path.clone(),
                    watched.clone(),
                    world
                        .look_up("persistence.sqlite._state.dbfile:_identity_is_truly_unlinked")
                        .await?,
                ]),
            )
            .await
    })
}

/// `persistence.sqlite._state.dbfile:iter_deleted_sqlite_sidecar_holders`
fn iter_deleted_sqlite_sidecar_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(list(vec![]));
        }
        let mut holders = list(vec![]);
        let mut done_1 = block(async {
            if equal(
                world,
                &world.look_up("sys:platform").await?,
                &text("darwin"),
            )
            .await?
            {
                holders = call(
                    world,
                    "persistence.sqlite._state.dbfile:_iter_darwin_sidecar_holders",
                    Args::new([db_path.clone()]),
                )
                .await?;
            } else if world
                .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
                .await?
            {
                let watched = call(
                    world,
                    "persistence.sqlite._state.dbfile:_watched_sqlite_sidecar_paths",
                    Args::new([db_path.clone()]),
                )
                .await?;
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._state.dbfile:_iter_proc_fd_targets",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let pid = part_4;
                    let target = part_5;
                    let fd_path = part_6;
                    let canonical = call(
                        world,
                        "persistence.sqlite._state.dbfile:canonical_sqlite_path",
                        Args::new([target.clone()]),
                    )
                    .await?;
                    if (contains(world, &target, &text(" (deleted)")).await?)
                        && (contains(world, &watched, &canonical).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._state.dbfile:_fd_is_truly_unlinked",
                                    Args::new([
                                        fd_path.clone(),
                                        item(world, &watched, &canonical).await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        world
                            .call(
                                &holders,
                                "append",
                                Args::new([Val::tuple([pid.clone(), target.clone()])]),
                            )
                            .await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_7.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.dbfile:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("deleted-WAL holder scan failed for %s: %s"),
                                db_path.clone(),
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
        Ok(holders.clone())
    })
}

/// `persistence.sqlite._state.dbfile:refuse_deleted_wal_generation`
fn refuse_deleted_wal_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let deleted_wal_generation_msg = world
            .look_up("persistence.sqlite._state.errors:_DELETED_WAL_GENERATION_MSG")
            .await?;
        let deletedwalgenerationerror = world
            .look_up("persistence.sqlite._state.errors:DeletedWalGenerationError")
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.dbfile:iter_deleted_sqlite_sidecar_holders",
                    Args::new([db_path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.dbfile:logger")
                    .await?,
                "error",
                Args::new([deleted_wal_generation_msg.clone()]),
            )
            .await?;
        return Err(raised(
            world,
            &world
                .call(
                    &deletedwalgenerationerror,
                    "__call__",
                    Args::new([deleted_wal_generation_msg.clone()]),
                )
                .await?,
        )
        .await);
    })
}

/// `persistence.sqlite._state.dbfile:_fsync_path`
fn fsync_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_windows = world
            .look_up("persistence.sqlite._state.repair:_IS_WINDOWS")
            .await?;
        if world.is_true(&is_windows).await? {
            return Ok(Val::None);
        }
        let fd = call(
            world,
            "os:open",
            Args::new([path.clone(), world.look_up("os:O_RDONLY").await?]),
        )
        .await?;
        let done_1 = block(async {
            call(world, "os:fsync", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:_own_descriptor_for_identity`
fn own_descriptor_for_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        if !world.is_true(&identity).await? {
            return Ok(Val::None);
        }
        let wanted = call(world, "builtins:tuple", Args::new([identity.clone()])).await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &{
                let first_5 = call(
                    world,
                    "persistence.sqlite._state.dbfile:own_descriptors",
                    Args::default(),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_4).await?;
                let fd = part_6;
                let ident = part_7;
                if !(equal(world, &ident, &wanted).await?) {
                    continue;
                }
                found_1 = Some(fd.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `persistence.sqlite._state.dbfile:_copy_range`
fn copy_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read = locals.take("read");
        let dest = locals.take("dest");
        let size = locals.take("size");
        let digest = call(world, "hashlib:sha256", Args::default()).await?;
        let part = world
            .call(
                &dest,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&dest, "name").await?,
                    &text(".part"),
                )
                .await?]),
            )
            .await?;
        let mut offset = Val::Int(0);
        let mut done_1 = block(async {
let scope_2 = call(world, "builtins:open", Args::new([part.clone(), text("wb")])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let out = entered_4;
while ordered(world, &offset, &size, std::cmp::Ordering::is_lt).await? {
let chunk = world.call(&read, "__call__", Args::new([offset.clone(), call(world, "builtins:min", Args::new([world.look_up("persistence.sqlite._state.dbfile:_CAPTURE_CHUNK_BYTES").await?, op(world, Op::Sub, &size, &offset).await?])).await?])).await?;
if !world.is_true(&chunk).await? {
break;
}
world.call(&out, "write", Args::new([chunk.clone()])).await?;
world.call(&digest, "update", Args::new([chunk.clone()])).await?;
offset = change(world, Op::Add, &offset, &call(world, "builtins:len", Args::new([chunk.clone()])).await?).await?;
}
world.call(&out, "flush", Args::default()).await?;
call(world, "os:fsync", Args::new([world.call(&out, "fileno", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &part,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    return Err(error_5.clone());
                })
                .await;
            }
        }
        done_1?;
        if !equal(world, &offset, &size).await? {
            world
                .call(
                    &part,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            return Err(raised(world, &call(world, "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("short read copying ");
shown_6 += &shown(world, &world.get(&dest, "name").await?, ' ', "").await?;
shown_6.push_str(": ");
shown_6 += &shown(world, &offset, ' ', "").await?;
shown_6.push_str(" of ");
shown_6 += &shown(world, &size, ' ', "").await?;
shown_6.push_str(" bytes — the retired generation is NOT fully captured; the handle stays open for a retry");
Val::from(shown_6) }])).await?).await);
        }
        call(world, "os:replace", Args::new([part.clone(), dest.clone()])).await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("file"), world.get(&dest, "name").await?);
            new_7.put(text("bytes"), offset.clone());
            new_7.put(
                text("sha256"),
                world.call(&digest, "hexdigest", Args::default()).await?,
            );
            new_7.done()
        })
    })
}

/// `persistence.sqlite._state.dbfile:_copy_descriptor`
fn copy_descriptor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.shared("fd");
        let dest = locals.take("dest");
        let size = locals.take("size");
        call(
            world,
            "persistence.sqlite._state.dbfile:_copy_range",
            Args::new([
                world.closure(
                    "persistence.sqlite._state.dbfile:_copy_descriptor.<locals>.<lambda>",
                    &[],
                    copy_descriptor_lambda,
                    vec![
                        Param {
                            name: "offset",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "length",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[("fd", &fd)],
                ),
                dest.clone(),
            ])
            .with("size", size.clone()),
        )
        .await
    })
}

/// `persistence.sqlite._state.dbfile:_copy_descriptor.<locals>.<lambda>`
fn copy_descriptor_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let offset = locals.take("offset");
        let length = locals.take("length");
        let fd = locals.shared("fd");
        Ok(call(
            world,
            "os:pread",
            Args::new([fd.get(), length.clone(), offset.clone()]),
        )
        .await?)
    })
}

/// `persistence.sqlite._state.dbfile:_copy_main_image`
fn copy_main_image(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.shared("db_path");
        let dest = locals.take("dest");
        let size = locals.take("size");
        call(
            world,
            "persistence.sqlite._state.dbfile:_copy_range",
            Args::new([
                world.closure(
                    "persistence.sqlite._state.dbfile:_copy_main_image.<locals>.<lambda>",
                    &[],
                    copy_main_image_lambda,
                    vec![
                        Param {
                            name: "offset",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "length",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[("db_path", &db_path)],
                ),
                dest.clone(),
            ])
            .with("size", size.clone()),
        )
        .await
    })
}

/// `persistence.sqlite._state.dbfile:_copy_main_image.<locals>.<lambda>`
fn copy_main_image_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let offset = locals.take("offset");
        let length = locals.take("length");
        let db_path = locals.shared("db_path");
        Ok(call(
            world,
            "persistence.sqlite._state.dbfile:_pread_db_range",
            Args::new([db_path.get(), offset.clone(), length.clone()]),
        )
        .await?)
    })
}

/// `persistence.sqlite._state.dbfile:_parse_sqlite_header`
fn parse_sqlite_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let header = locals.take("header");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([header.clone()])).await?,
            &world
                .look_up("persistence.sqlite._state.dbfile:_SQLITE_HEADER_BYTES")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &header,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?,
                &Val::from(vec![
                    83, 81, 76, 105, 116, 101, 32, 102, 111, 114, 109, 97, 116, 32, 51, 0,
                ]),
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("valid"), Val::Bool(false));
                new_1.done()
            });
        }
        let raw_page_size = item(
            world,
            &call(
                world,
                "struct:unpack",
                Args::new([
                    text(">H"),
                    item(
                        world,
                        &header,
                        &slice(world, Val::Int(16), Val::Int(18), Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?;
        let state_db_application_id_offset = world
            .look_up("persistence.sqlite._state.errors:_STATE_DB_APPLICATION_ID_OFFSET")
            .await?;
        let fields = {
            let new_2 = NewDict::default();
            new_2.put(text("change_counter"), Val::Int(24));
            new_2.put(text("page_count"), Val::Int(28));
            new_2.put(text("user_version"), Val::Int(60));
            new_2.put(
                text("application_id"),
                state_db_application_id_offset.clone(),
            );
            new_2.put(text("version_valid_for"), Val::Int(92));
            new_2.done()
        };
        let parsed = {
            let new_3 = NewDict::default();
            let mut each_4 =
                Each::of(world, &world.call(&fields, "items", Args::default()).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let name = part_6;
                let off = part_7;
                new_3.put(
                    name.clone(),
                    item(
                        world,
                        &call(
                            world,
                            "struct:unpack",
                            Args::new([
                                text(">I"),
                                item(
                                    world,
                                    &header,
                                    &slice(
                                        world,
                                        off.clone(),
                                        op(world, Op::Add, &off, &Val::Int(4)).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
            }
            new_3.done()
        };
        Ok({
            let new_8 = NewDict::default();
            new_8.put(text("valid"), Val::Bool(true));
            new_8.put(
                text("page_size"),
                if equal(world, &raw_page_size, &Val::Int(1)).await? {
                    Val::Int(65_536)
                } else {
                    raw_page_size.clone()
                },
            );
            new_8.all(&parsed, world).await?;
            new_8.done()
        })
    })
}

/// `persistence.sqlite._state.dbfile:capture_retired_wal_generation`
fn capture_retired_wal_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut db_path = locals.take("db_path");
        let sidecar_identity = locals.take("sidecar_identity");
        let trigger = locals.take("trigger");
        db_path = call(
            world,
            "persistence.sqlite._state.dbfile:Path",
            Args::new([db_path.clone()]),
        )
        .await?;
        let wal_identity = call(
            world,
            "builtins:tuple",
            Args::new([{
                let first_1 = world
                    .call(&sidecar_identity, "get", Args::new([text("-wal")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        if !world.is_true(&wal_identity).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("no recorded WAL generation identity for ");
                        shown_2 += &shown(world, &db_path, ' ', "").await?;
                        shown_2.push_str("; refusing to guess it by pathname");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let wal_fd = call(
            world,
            "persistence.sqlite._state.dbfile:_own_descriptor_for_identity",
            Args::new([wal_identity.clone()]),
        )
        .await?;
        if wal_fd.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("this process no longer holds the retired WAL inode ");
                        shown_3 += &shown(world, &wal_identity, ' ', "").await?;
                        shown_3.push_str(" of ");
                        shown_3 += &shown(world, &db_path, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut wal_size = Val::None;
        let mut exc = Val::None;
        let mut done_4 = block(async {
            wal_size = world
                .get(
                    &call(world, "os:fstat", Args::new([wal_fd.clone()])).await?,
                    "st_size",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("cannot stat the retired WAL of ");
                                shown_6 += &shown(world, &db_path, ' ', "").await?;
                                shown_6.push_str(": ");
                                shown_6 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_6)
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
        done_4?;
        let stem = {
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &world.get(&db_path, "name").await?, ' ', "").await?;
            shown_7 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._state.dbfile:RETIRED_GENERATION_DIR_SUFFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "time:strftime",
                    Args::new([
                        text("%Y%m%d-%H%M%S"),
                        call(world, "time:gmtime", Args::default()).await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str("-");
            shown_7 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_7)
        };
        let mut final_ = world
            .call(&db_path, "with_name", Args::new([stem.clone()]))
            .await?;
        let mut n = Val::Int(0);
        while world
            .is_true(&world.call(&final_, "exists", Args::default()).await?)
            .await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &final_,
                                    "with_name",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &world.get(&final_, "name").await?,
                                        &text(".partial"),
                                    )
                                    .await?]),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
            final_ = world
                .call(
                    &db_path,
                    "with_name",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8 += &shown(world, &stem, ' ', "").await?;
                        shown_8.push_str("-");
                        shown_8 += &shown(world, &n, ' ', "").await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?;
        }
        let staging = world
            .call(
                &final_,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&final_, "name").await?,
                    &text(".partial"),
                )
                .await?]),
            )
            .await?;
        let mut done_9 = block(async {
world.call(&staging, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(false))).await?;
let manifest = { let new_10 = NewDict::default();
new_10.put(text("version"), world.look_up("persistence.sqlite._state.dbfile:RETIRED_GENERATION_MANIFEST_VERSION").await?);
new_10.put(text("database"), call(world, "builtins:str", Args::new([db_path.clone()])).await?);
new_10.put(text("trigger"), trigger.clone());
new_10.put(text("pid"), call(world, "os:getpid", Args::default()).await?);
new_10.put(text("captured_at"), call(world, "time:strftime", Args::new([text("%Y-%m-%dT%H:%M:%SZ"), call(world, "time:gmtime", Args::default()).await?])).await?);
new_10.put(text("python"), item(world, &call(world, "sys:version.split", Args::default()).await?, &Val::Int(0)).await?);
new_10.put(text("sqlite"), world.look_up("sqlite3:sqlite_version").await?);
new_10.put(text("wal"), { let new_11 = NewDict::default();
new_11.put(text("identity"), call(world, "builtins:list", Args::new([wal_identity.clone()])).await?);
new_11.all(&call(world, "persistence.sqlite._state.dbfile:_copy_descriptor", Args::new([wal_fd.clone(), op(world, Op::Div, &staging, &op(world, Op::Add, &world.get(&db_path, "name").await?, &text("-wal")).await?).await?]).with("size", wal_size.clone())).await?, world).await?;
new_11.done() });
new_10.put(text("shm"), Val::None);
new_10.put(text("path_generation_at_capture"), { let new_12 = NewDict::default();
let mut each_13 = Each::of(world, &world.call(&call(world, "persistence.sqlite._state.dbfile:_stat_sqlite_sidecar_identity", Args::new([db_path.clone()])).await?, "items", Args::default()).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let [part_15, part_16] = unpack(world, &thing_14).await?;
let suffix = part_15;
let ident = part_16;
new_12.put(suffix.clone(), call(world, "builtins:list", Args::new([ident.clone()])).await?);
}
new_12.done() });
new_10.put(text("note"), text("Frames in the captured WAL were committed by the retired generation. Whether they belong on top of the main file now at the path is an operator decision; inspect the copied image with `hermes sessions recover --inspect-only` first."));
new_10.done() };
let shm_identity = call(world, "builtins:tuple", Args::new([{ let first_17 = world.call(&sidecar_identity, "get", Args::new([text("-shm")])).await?;
if world.is_true(&first_17).await? { first_17 } else { Val::tuple([]) } }])).await?;
let shm_fd = if world.is_true(&shm_identity).await? { call(world, "persistence.sqlite._state.dbfile:_own_descriptor_for_identity", Args::new([shm_identity.clone()])).await? } else { Val::None };
if !shm_fd.is_none() {
let scope_18 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_18).await?;
let done_19 = block(async {
put_item(world, &manifest, &text("shm"), { let new_20 = NewDict::default();
new_20.put(text("identity"), call(world, "builtins:list", Args::new([shm_identity.clone()])).await?);
new_20.all(&call(world, "persistence.sqlite._state.dbfile:_copy_descriptor", Args::new([shm_fd.clone(), op(world, Op::Div, &staging, &op(world, Op::Add, &world.get(&db_path, "name").await?, &text("-shm")).await?).await?]).with("size", world.get(&call(world, "os:fstat", Args::new([shm_fd.clone()])).await?, "st_size").await?)).await?, world).await?;
new_20.done() }).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_18, done_19).await?;
}
let header = call(world, "persistence.sqlite._state.dbfile:_pread_db_range", Args::new([db_path.clone(), Val::Int(0), world.look_up("persistence.sqlite._state.dbfile:_SQLITE_HEADER_BYTES").await?])).await?;
if header.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError", Args::new([{ let mut shown_21 = String::new();
shown_21.push_str("cannot read the main image header of ");
shown_21 += &shown(world, &db_path, ' ', "").await?;
Val::from(shown_21) }])).await?).await);
}
let main_size = world.get(&call(world, "os:stat", Args::new([db_path.clone()])).await?, "st_size").await?;
let main = { let new_22 = NewDict::default();
new_22.put(text("identity"), { let first_23 = call(world, "builtins:list", Args::new([{ let first_24 = call(world, "persistence.sqlite._state.dbfile:_stat_db_file_identity", Args::new([db_path.clone()])).await?;
if world.is_true(&first_24).await? { first_24 } else { Val::tuple([]) } }])).await?;
if world.is_true(&first_23).await? { first_23 } else { Val::None } });
new_22.put(text("size"), main_size.clone());
new_22.put(text("header"), call(world, "persistence.sqlite._state.dbfile:_parse_sqlite_header", Args::new([header.clone()])).await?);
new_22.done() };
if ordered(world, &main_size, &world.look_up("persistence.sqlite._state.dbfile:RETIRED_GENERATION_MAIN_IMAGE_MAX_BYTES").await?, std::cmp::Ordering::is_le).await? {
world.call(&main, "update", Args::default().with("mode", text("copied")).all_named(&call(world, "persistence.sqlite._state.dbfile:_copy_main_image", Args::new([db_path.clone(), op(world, Op::Div, &staging, &world.get(&db_path, "name").await?).await?]).with("size", main_size.clone())).await?, world).await?).await?;
}
else {
let header_file = op(world, Op::Div, &staging, &op(world, Op::Add, &world.get(&db_path, "name").await?, &text(".header")).await?).await?;
world.call(&header_file, "write_bytes", Args::new([header.clone()])).await?;
call(world, "persistence.sqlite._state.dbfile:_fsync_path", Args::new([header_file.clone()])).await?;
world.call(&main, "update", Args::default().with("mode", text("header_only")).with("file", world.get(&header_file, "name").await?).with("bytes", call(world, "builtins:len", Args::new([header.clone()])).await?)).await?;
}
put_item(world, &manifest, &text("main"), main.clone()).await?;
let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
world.call(&atomic_json_write, "__call__", Args::new([op(world, Op::Div, &staging, &world.look_up("persistence.sqlite._state.dbfile:RETIRED_GENERATION_MANIFEST").await?).await?, manifest.clone()]).with("sort_keys", Val::Bool(true))).await?;
call(world, "persistence.sqlite._state.dbfile:_fsync_path", Args::new([staging.clone()])).await?;
call(world, "os:replace", Args::new([staging.clone(), final_.clone()])).await?;
call(world, "persistence.sqlite._state.dbfile:_fsync_path", Args::new([world.get(&final_, "parent").await?])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_25) = &done_9 {
            let error_25 = error_25.clone();
            if takes(
                world,
                &error_25,
                &world
                    .look_up("persistence.sqlite._state.dbfile:RetiredGenerationCaptureError")
                    .await?,
            )
            .await?
            {
                done_9 = block(async {
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([staging.clone()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?;
                    return Err(error_25.clone());
                })
                .await;
            } else if takes(world, &error_25, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_25.clone());
                done_9 = block(async {
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([staging.clone()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?;
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._state.dbfile:RetiredGenerationCaptureError",
                            Args::new([{
                                let mut shown_26 = String::new();
                                shown_26.push_str("could not write the retired WAL generation of ");
                                shown_26 += &shown(world, &db_path, ' ', "").await?;
                                shown_26.push_str(" under ");
                                shown_26 += &shown(world, &staging, ' ', "").await?;
                                shown_26.push_str(": ");
                                shown_26 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_26)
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
        done_9?;
        Ok(final_.clone())
    })
}

/// `persistence.sqlite._state.dbfile:_connect_tracked_db`
fn connect_tracked_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let tracking_path = locals.take("tracking_path");
        let kwargs = locals.take("kwargs");
        let mut connect_tracked = Val::None;
        let mut done_1 = block(async {
            connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._state.dbfile:logger").await?, "debug", Args::new([text("hermes_cli.sqlite_safe_read unavailable; opening %s untracked (byte-probe guard inactive in this install)"), path.clone()])).await?;
return Ok(Flow::Return(call(world, "sqlite3:connect", Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]).all_named(&kwargs, world).await?).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &connect_tracked,
                "__call__",
                Args::new([path.clone()])
                    .with("tracking_path", tracking_path.clone())
                    .with("connect_fn", world.look_up("sqlite3:connect").await?)
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `persistence.sqlite._state.dbfile:_preopen_header`
fn preopen_header(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                return Ok(Flow::Return(Val::None));
            }
            world.call(&path, "stat", Args::default()).await?;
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
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                world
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

/// `persistence.sqlite._state.dbfile:is_zeroed_state_db`
fn is_zeroed_state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let probe_bytes = locals.take("probe_bytes");
        let force = locals.take("force");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite._state.dbfile:is_zeroed_sqlite_file",
                    Args::new([path.clone()])
                        .with("probe_bytes", probe_bytes.clone())
                        .with("force", force.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let head = call(
            world,
            "persistence.sqlite._state.dbfile:_preopen_header",
            Args::new([path.clone(), probe_bytes.clone(), force.clone()]),
        )
        .await?;
        Ok({
            let first_8 = Val::Bool(!head.is_none());
            if world.is_true(&first_8).await? {
                {
                    let first_7 = Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(
                                        &head,
                                        "startswith",
                                        Args::new([Val::from(vec![
                                            83, 81, 76, 105, 116, 101, 32, 102, 111, 114, 109, 97,
                                            116, 32, 51,
                                        ])]),
                                    )
                                    .await?,
                            )
                            .await?),
                    );
                    if world.is_true(&first_7).await? {
                        Val::Bool({
                            let mut found_3 = true;
                            let mut each_5 = Each::of(world, &head).await?;
                            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                                let b = thing_6;
                                if !(equal(world, &b, &Val::Int(0)).await?) {
                                    found_3 = false;
                                    break 'search_4;
                                }
                            }
                            found_3
                        })
                    } else {
                        first_7
                    }
                }
            } else {
                first_8
            }
        })
    })
}

/// `persistence.sqlite._state.dbfile:has_invalid_sqlite_header_preopen`
fn has_invalid_sqlite_header_preopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let probe_bytes = locals.take("probe_bytes");
        let force = locals.take("force");
        let head = call(
            world,
            "persistence.sqlite._state.dbfile:_preopen_header",
            Args::new([path.clone(), probe_bytes.clone(), force.clone()]),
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
                    .await?),
        ))
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock`
fn quarantine_cross_process_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let lock_path = world
            .call(
                &path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&path, "name").await?,
                    &text(".quarantine.lock"),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &world.get(&lock_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let handle = Shared::of(
            world
                .call(&lock_path, "open", Args::new([text("a+b")]))
                .await?,
        );
        let mut acquired = Val::Bool(false);
        let mut unlock = Val::None;
        let done_1 = block(async {
let mut try_lock = Val::None;
if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
let msvcrt = Shared::of(world.look_up("msvcrt").await?);
let lock = Shared::of(world.closure("persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>._lock", &[], quarantine_cross_process_lock_lock, vec![Param { name: "mode", kind: "", default: None }], &[("handle", &handle), ("msvcrt", &msvcrt)]));
try_lock = world.closure("persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>", &[], quarantine_cross_process_lock_lambda, vec![], &[("_lock", &lock), ("msvcrt", &msvcrt)]);
unlock = world.closure("persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>", &[], quarantine_cross_process_lock_lambda_2, vec![], &[("_lock", &lock), ("msvcrt", &msvcrt)]);
}
else {
let fcntl = Shared::of(world.look_up("fcntl").await?);
try_lock = world.closure("persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>", &[], quarantine_cross_process_lock_lambda_3, vec![], &[("fcntl", &fcntl), ("handle", &handle)]);
unlock = world.closure("persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>", &[], quarantine_cross_process_lock_lambda_4, vec![], &[("fcntl", &fcntl), ("handle", &handle)]);
}
let deadline = op(world, Op::Add, &call(world, "time:monotonic", Args::default()).await?, &timeout).await?;
while !world.is_true(&acquired).await? {
let mut done_2 = block(async {
world.call(&try_lock, "__call__", Args::default()).await?;
acquired = Val::Bool(true);
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
done_2 = block(async {
if ordered(world, &call(world, "time:monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await? {
return Ok(Flow::Break);
}
call(world, "time:sleep", Args::new([Val::Float(0.02)])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_2? {
Flow::Break => break,
Flow::Next | Flow::Return(_) | Flow::Continue => {}
}
}
locals.give(acquired.clone()).await?;
Ok(Flow::Next)
}).await;
        block(async {
            let mut done_5 = block(async {
                if world.is_true(&acquired).await? {
                    world.call(&unlock, "__call__", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async { Ok(Flow::Next) }).await;
                }
            }
            block(async {
                world.call(&handle.get(), "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_5?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>._lock`
fn quarantine_cross_process_lock_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        let handle = locals.shared("handle");
        let msvcrt = locals.shared("msvcrt");
        world
            .call(&handle.get(), "seek", Args::new([Val::Int(0)]))
            .await?;
        world
            .call(
                &msvcrt.get(),
                "locking",
                Args::new([
                    world.call(&handle.get(), "fileno", Args::default()).await?,
                    mode.clone(),
                    Val::Int(1),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>`
fn quarantine_cross_process_lock_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.shared("_lock");
        let msvcrt = locals.shared("msvcrt");
        Ok(world
            .call(
                &lock.get(),
                "__call__",
                Args::new([world.get(&msvcrt.get(), "LK_NBLCK").await?]),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>`
fn quarantine_cross_process_lock_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.shared("_lock");
        let msvcrt = locals.shared("msvcrt");
        Ok(world
            .call(
                &lock.get(),
                "__call__",
                Args::new([world.get(&msvcrt.get(), "LK_UNLCK").await?]),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>`
fn quarantine_cross_process_lock_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fcntl = locals.shared("fcntl");
        let handle = locals.shared("handle");
        Ok(world
            .call(
                &fcntl.get(),
                "flock",
                Args::new([
                    world.call(&handle.get(), "fileno", Args::default()).await?,
                    op(
                        world,
                        Op::Or,
                        &world.get(&fcntl.get(), "LOCK_EX").await?,
                        &world.get(&fcntl.get(), "LOCK_NB").await?,
                    )
                    .await?,
                ]),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>.<lambda>`
fn quarantine_cross_process_lock_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fcntl = locals.shared("fcntl");
        let handle = locals.shared("handle");
        Ok(world
            .call(
                &fcntl.get(),
                "flock",
                Args::new([
                    world.call(&handle.get(), "fileno", Args::default()).await?,
                    world.get(&fcntl.get(), "LOCK_UN").await?,
                ]),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_invalid_state_db`
fn quarantine_invalid_state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        let already_locked = locals.take("already_locked");
        let do_quarantine = world.closure(
            "persistence.sqlite._state.dbfile:quarantine_invalid_state_db.<locals>._do_quarantine",
            &[],
            quarantine_invalid_state_db_do_quarantine,
            vec![],
            &[("path", &path)],
        );
        if world.is_true(&already_locked).await? {
            return world
                .call(&do_quarantine, "__call__", Args::default())
                .await;
        }
        let scope_1 = call(
            world,
            "persistence.sqlite._state.dbfile:quarantine_cross_process_lock",
            Args::new([path.get()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let acquired = entered_3;
if !world.is_true(&acquired).await? {
world.call(&world.look_up("persistence.sqlite._state.dbfile:logger").await?, "error", Args::new([text("quarantine lock for %s not acquired within 5s — refusing to quarantine without the cross-process lock. The invalid file is left in place. If sessions fail to load, run `hermes sessions recover --source <state.db> --inspect-only`, or restore a snapshot with `/snapshot list` / `/snapshot restore <id>` (terminal `hermes` chat only)."), path.get()])).await?;
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return(world.call(&do_quarantine, "__call__", Args::default()).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.dbfile:quarantine_invalid_state_db.<locals>._do_quarantine`
fn quarantine_invalid_state_db_do_quarantine(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        if !(world
            .is_true(&world.call(&path.get(), "exists", Args::default()).await?)
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.dbfile:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("quarantine_invalid_state_db: %s already moved by another process"),
                        path.get(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.dbfile:has_invalid_sqlite_header_preopen",
                    Args::new([path.get()]),
                )
                .await?,
            )
            .await?)
        {
            world.call(&world.look_up("persistence.sqlite._state.dbfile:logger").await?, "info", Args::new([text("quarantine_invalid_state_db: %s is no longer invalid (another process quarantined it and a fresh DB was created)"), path.get()])).await?;
            return Ok(Val::None);
        }
        let kind = if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.dbfile:is_zeroed_state_db",
                    Args::new([path.get()]),
                )
                .await?,
            )
            .await?
        {
            text("zeroed")
        } else {
            text("notadb")
        };
        let mut ts = Val::None;
        let mut done_1 = block(async {
            ts = call(world, "time:strftime", Args::new([text("%Y%m%d-%H%M%S")])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    ts = text("unknown");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let stem = {
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&path.get(), "name").await?, ' ', "").await?;
            shown_3.push_str(".");
            shown_3 += &shown(world, &kind, ' ', "").await?;
            shown_3.push_str("-");
            shown_3 += &shown(world, &ts, ' ', "").await?;
            shown_3.push_str("-");
            shown_3 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        let mut dest = world
            .call(
                &path.get(),
                "with_name",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &stem, ' ', "").await?;
                    shown_4.push_str(".bak");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        let mut n = Val::Int(0);
        while world
            .is_true(&world.call(&dest, "exists", Args::default()).await?)
            .await?
        {
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
            dest = world
                .call(
                    &path.get(),
                    "with_name",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &stem, ' ', "").await?;
                        shown_5.push_str("-");
                        shown_5 += &shown(world, &n, ' ', "").await?;
                        shown_5.push_str(".bak");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        let mut done_6 = block(async {
            world
                .call(&path.get(), "rename", Args::new([dest.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_7.clone());
                done_6 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.dbfile:logger")
                                .await?,
                            "error",
                            Args::new([
                                text("Failed to quarantine invalid %s: %s"),
                                path.get(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut each_8 = Each::of(world, &Val::tuple([text("-wal"), text("-shm")])).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let suffix = thing_9;
            let side = call(
                world,
                "persistence.sqlite._state.dbfile:Path",
                Args::new([op(
                    world,
                    Op::Add,
                    &call(world, "builtins:str", Args::new([path.get()])).await?,
                    &suffix,
                )
                .await?]),
            )
            .await?;
            if world
                .is_true(&world.call(&side, "exists", Args::default()).await?)
                .await?
            {
                let scope_10 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    world
                        .call(
                            &side,
                            "rename",
                            Args::new([call(
                                world,
                                "persistence.sqlite._state.dbfile:Path",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:str", Args::new([dest.clone()])).await?,
                                    &suffix,
                                )
                                .await?]),
                            )
                            .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_10, done_11).await?;
            }
        }
        Ok(dest.clone())
    })
}

/// `persistence.sqlite._state.dbfile:collect_state_db_stats`
fn collect_state_db_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let stats = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([Val::tuple([
                    text("page_count"),
                    text("page_size"),
                    text("freelist_count"),
                    text("logical_size_bytes"),
                    text("wal_size_bytes"),
                    text("journal_mode"),
                    text("messages"),
                    text("sessions"),
                    text("fts_tables"),
                    text("fts_storage_version"),
                    text("fts_storage_upgrade_needed"),
                    text("fts_teardown_pending"),
                    text("fts_rebuild_pending"),
                    text("fts_rebuild_high_water"),
                    text("fts_rebuild_progress"),
                    text("fts_rebuild_deferral"),
                ])]),
            )
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let wal_path = call(
                world,
                "persistence.sqlite._state.dbfile:Path",
                Args::new([op(
                    world,
                    Op::Add,
                    &call(world, "builtins:str", Args::new([db_path.clone()])).await?,
                    &text("-wal"),
                )
                .await?]),
            )
            .await?;
            put_item(
                world,
                &stats,
                &text("wal_size_bytes"),
                if world
                    .is_true(&world.call(&wal_path, "exists", Args::default()).await?)
                    .await?
                {
                    world
                        .get(
                            &world.call(&wal_path, "stat", Args::default()).await?,
                            "st_size",
                        )
                        .await?
                } else {
                    Val::Int(0)
                },
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let conn = Shared::of(Val::None);
        let mut done_3 = block(async {
            conn.set(
                call(
                    world,
                    "persistence.sqlite._state.dbfile:_connect_tracked_db",
                    Args::new([call(
                        world,
                        "persistence.sqlite._state.dbfile:read_only_db_uri",
                        Args::new([db_path.clone()]),
                    )
                    .await?])
                    .with(
                        "tracking_path",
                        call(
                            world,
                            "persistence.sqlite._state.dbfile:Path",
                            Args::new([db_path.clone()]),
                        )
                        .await?,
                    )
                    .with("uri", Val::Bool(true))
                    .with("timeout", Val::Float(2.0)),
                )
                .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.dbfile:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("collect_state_db_stats: cannot open %s read-only: %s"),
                                db_path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(stats.clone()));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let scalar = Shared::of(world.closure(
            "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._scalar",
            &[],
            collect_state_db_stats_scalar,
            vec![
                Param {
                    name: "sql",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "params",
                    kind: "",
                    default: Some(Val::tuple([])),
                },
            ],
            &[("conn", &conn)],
        ));
        let int = Shared::of(world.closure(
            "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._int",
            &[],
            collect_state_db_stats_int,
            vec![
                Param {
                    name: "sql",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "params",
                    kind: "",
                    default: Some(Val::tuple([])),
                },
            ],
            &[("_scalar", &scalar)],
        ));
        let meta_int = world.closure(
            "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._meta_int",
            &[],
            collect_state_db_stats_meta_int,
            vec![Param {
                name: "key",
                kind: "",
                default: None,
            }],
            &[("_int", &int)],
        );
        let done_5 = block(async {
put_item(world, &stats, &text("page_count"), world.call(&int.get(), "__call__", Args::new([text("PRAGMA page_count")])).await?).await?;
put_item(world, &stats, &text("page_size"), world.call(&int.get(), "__call__", Args::new([text("PRAGMA page_size")])).await?).await?;
if (!item(world, &stats, &text("page_count")).await?.is_none()) && (!item(world, &stats, &text("page_size")).await?.is_none()) {
put_item(world, &stats, &text("logical_size_bytes"), op(world, Op::Mul, &item(world, &stats, &text("page_count")).await?, &item(world, &stats, &text("page_size")).await?).await?).await?;
}
put_item(world, &stats, &text("freelist_count"), world.call(&int.get(), "__call__", Args::new([text("PRAGMA freelist_count")])).await?).await?;
let jm = world.call(&scalar.get(), "__call__", Args::new([text("PRAGMA journal_mode")])).await?;
put_item(world, &stats, &text("journal_mode"), if !jm.is_none() { call(world, "builtins:str", Args::new([jm.clone()])).await? } else { Val::None }).await?;
put_item(world, &stats, &text("messages"), world.call(&int.get(), "__call__", Args::new([text("SELECT COUNT(*) FROM messages")])).await?).await?;
put_item(world, &stats, &text("sessions"), world.call(&int.get(), "__call__", Args::new([text("SELECT COUNT(*) FROM sessions")])).await?).await?;
let scope_6 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_6).await?;
let done_7 = block(async {
let names = set(world, { let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type = 'table' AND name IN (?, ?)"), world.look_up("persistence.sqlite._state.dbfile:_FTS_TABLE_NAMES").await?])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let row_2 = thing_10;
all_8.push(item(world, &row_2, &Val::Int(0)).await?);
}
all_8 }).await?;
put_item(world, &stats, &text("fts_tables"), { let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &world.look_up("persistence.sqlite._state.dbfile:_FTS_TABLE_NAMES").await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let t = thing_13;
new_11.put(t.clone(), Val::Bool(contains(world, &names, &t).await?));
}
new_11.done() }).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_6, done_7).await?;
put_item(world, &stats, &text("fts_storage_version"), world.call(&meta_int, "__call__", Args::new([text("fts_storage_version")])).await?).await?;
let scope_14 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_14).await?;
let done_15 = block(async {
let fts_layout_drift = world.look_up("persistence.sqlite._schema_ddl:fts_layout_drift").await?;
put_item(world, &stats, &text("fts_storage_upgrade_needed"), call(world, "builtins:bool", Args::new([world.call(&fts_layout_drift, "__call__", Args::new([world.call(&conn.get(), "cursor", Args::default()).await?])).await?])).await?).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_14, done_15).await?;
let scope_16 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_16).await?;
let done_17 = block(async {
put_item(world, &stats, &text("fts_teardown_pending"), Val::Bool(!world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name LIKE 'fts\\_v22\\_trash\\_%' ESCAPE '\\' LIMIT 1")])).await?, "fetchone", Args::default()).await?.is_none())).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_16, done_17).await?;
let value_18 = world.call(&meta_int, "__call__", Args::new([text("fts_rebuild_high_water")])).await?;
put_item(world, &stats, &text("fts_rebuild_high_water"), value_18.clone()).await?;
let high_water = value_18.clone();
let value_19 = world.call(&meta_int, "__call__", Args::new([text("fts_rebuild_progress")])).await?;
put_item(world, &stats, &text("fts_rebuild_progress"), value_19.clone()).await?;
let progress = value_19.clone();
put_item(world, &stats, &text("fts_rebuild_pending"), if high_water.is_none() { Val::Bool(false) } else { Val::Bool(ordered(world, &{ let first_20 = progress.clone();
if world.is_true(&first_20).await? { first_20 } else { Val::Int(0) } }, &high_water, std::cmp::Ordering::is_lt).await?) }).await?;
let scope_21 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_21).await?;
let done_22 = block(async {
let row = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT value FROM state_meta WHERE key = ? LIMIT 1"), Val::tuple([world.look_up("persistence.sqlite._state.dbfile:FTS_REBUILD_DEFERRAL_KEY").await?])])).await?, "fetchone", Args::default()).await?;
let parsed = if world.is_true(&row).await? { call(world, "json:loads", Args::new([item(world, &row, &Val::Int(0)).await?])).await? } else { Val::None };
if world.is_instance(&parsed, &world.name("builtins:dict")?).await? {
put_item(world, &stats, &text("fts_rebuild_deferral"), parsed.clone()).await?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_21, done_22).await?;
Ok(Flow::Next)
}).await;
        block(async {
            let scope_24 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_24).await?;
            let done_25 = block(async {
                world.call(&conn.get(), "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_24, done_25).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_5?;
        Ok(stats.clone())
    })
}

/// `persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._scalar`
fn collect_state_db_stats_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sql = locals.take("sql");
        let params = locals.take("params");
        let conn = locals.shared("conn");
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(
                            &conn.get(),
                            "execute",
                            Args::new([sql.clone(), params.clone()]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(if world.is_true(&row).await? {
                item(world, &row, &Val::Int(0)).await?
            } else {
                Val::None
            }));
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

/// `persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._int`
fn collect_state_db_stats_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sql = locals.take("sql");
        let params = locals.take("params");
        let scalar = locals.shared("_scalar");
        let value = world
            .call(
                &scalar.get(),
                "__call__",
                Args::new([sql.clone(), params.clone()]),
            )
            .await?;
        Ok(if !value.is_none() {
            call(world, "builtins:int", Args::new([value.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._meta_int`
fn collect_state_db_stats_meta_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let int = locals.shared("_int");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &int.get(),
                        "__call__",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key = ?"),
                            Val::tuple([key.clone()]),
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

/// `persistence.sqlite._state.dbfile:count_db_holders`
fn count_db_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut done_1 = block(async {
            let target = call(
                world,
                "posixpath:realpath",
                Args::new([call(world, "builtins:str", Args::new([db_path.clone()])).await?]),
            )
            .await?;
            if equal(
                world,
                &world.look_up("sys:platform").await?,
                &text("darwin"),
            )
            .await?
            {
                let st = call(world, "os:stat", Args::new([target.clone()])).await?;
                let identity = Val::tuple([
                    world.get(&st, "st_dev").await?,
                    world.get(&st, "st_ino").await?,
                ]);
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:len",
                        Args::new([set(world, {
                            let mut all_2 = Vec::new();
                            let mut each_3 = Each::of(
                                world,
                                &world
                                    .call(
                                        &world
                                            .look_up("persistence.sqlite._state.dbfile:darwinfds")
                                            .await?,
                                        "iter_darwin_fd_targets",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let [part_5, part_6, part_7, part_8] =
                                    unpack(world, &thing_4).await?;
                                let pid = part_5;
                                let _fd = part_6;
                                let _path = part_7;
                                let ident = part_8;
                                if !(equal(world, &ident, &identity).await?) {
                                    continue;
                                }
                                all_2.push(pid.clone());
                            }
                            all_2
                        })
                        .await?]),
                    )
                    .await?,
                ));
            }
            if !(world
                .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:len",
                    Args::new([set(world, {
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite._state.dbfile:_iter_proc_fd_targets",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let [part_12, part_13, part_14] = unpack(world, &thing_11).await?;
                            let pid = part_12;
                            let link = part_13;
                            let _fd_path = part_14;
                            if !(equal(world, &link, &target).await?) {
                                continue;
                            }
                            all_9.push(pid.clone());
                        }
                        all_9
                    })
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_15) = &done_1 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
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

/// `persistence.sqlite._state.dbfile:_is_inactive_orphan_desktop_holder`
fn is_inactive_orphan_desktop_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ppid = locals.take("ppid");
        let age_seconds = locals.take("age_seconds");
        let min_age_seconds = locals.take("min_age_seconds");
        let ephemeral_backend = locals.take("ephemeral_backend");
        let connection_statuses = locals.take("connection_statuses");
        Ok({
            let first_3 =
                Val::Bool(contains(world, &Val::tuple([Val::Int(0), Val::Int(1)]), &ppid).await?);
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        ordered(
                            world,
                            &age_seconds,
                            &min_age_seconds,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = ephemeral_backend.clone();
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !contains(world, &connection_statuses, &text("ESTABLISHED"))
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

/// `persistence.sqlite._state.dbfile:_concrete_state_db_holder_pids`
fn concrete_state_db_holder_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let holders = locals.take("holders");
        let canonical_db = call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "posixpath:abspath",
                Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
            )
            .await?]),
        )
        .await?;
        let watched = set(
            world,
            vec![
                canonical_db.clone(),
                op(world, Op::Add, &canonical_db, &text("-wal")).await?,
                op(world, Op::Add, &canonical_db, &text("-shm")).await?,
            ],
        )
        .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &holders).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5] = unpack(world, &thing_3).await?;
                            let pid = part_4;
                            let path = part_5;
                            if !((ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                .await?)
                                && (contains(
                                    world,
                                    &watched,
                                    &call(
                                        world,
                                        "persistence.sqlite._state.dbfile:canonical_sqlite_path",
                                        Args::new([path.clone()]),
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_1.push(pid.clone());
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.dbfile:_prepare_connection_retirement",
        prepare_connection_retirement
    ),
    code!(
        "persistence.sqlite._state.dbfile:_is_operator_store_link",
        is_operator_store_link
    ),
    code!(
        "persistence.sqlite._state.dbfile:refuse_planted_state_db_link",
        refuse_planted_state_db_link
    ),
    code!(
        "persistence.sqlite._state.dbfile:_chmod_pinned_inode",
        chmod_pinned_inode
    ),
    code!(
        "persistence.sqlite._state.dbfile:_pread_db_range",
        pread_db_range
    ),
    code!(
        "persistence.sqlite._state.dbfile:header_probes_under",
        header_probes_under
    ),
    code!(
        "persistence.sqlite._state.dbfile:inodes_with_other_descriptors",
        inodes_with_other_descriptors
    ),
    code!(
        "persistence.sqlite._state.dbfile:close_header_probe_if_unchanged",
        close_header_probe_if_unchanged
    ),
    code!(
        "persistence.sqlite._state.dbfile:_pread_db_header",
        pread_db_header
    ),
    code!(
        "persistence.sqlite._state.dbfile:_read_sqlite_application_id",
        read_sqlite_application_id
    ),
    code!(
        "persistence.sqlite._state.dbfile:_stat_sqlite_sidecar_identity",
        stat_sqlite_sidecar_identity
    ),
    code!(
        "persistence.sqlite._state.dbfile:_watched_sqlite_sidecar_paths",
        watched_sqlite_sidecar_paths
    ),
    code!(
        "persistence.sqlite._state.dbfile:_identity_is_truly_unlinked",
        identity_is_truly_unlinked
    ),
    code!(
        "persistence.sqlite._state.dbfile:_fd_is_truly_unlinked",
        fd_is_truly_unlinked
    ),
    code!(
        "persistence.sqlite._state.dbfile:_iter_proc_fd_targets",
        iter_proc_fd_targets
    ),
    code!(
        "persistence.sqlite._state.dbfile:_iter_darwin_sidecar_holders",
        iter_darwin_sidecar_holders
    ),
    code!(
        "persistence.sqlite._state.dbfile:iter_deleted_sqlite_sidecar_holders",
        iter_deleted_sqlite_sidecar_holders
    ),
    code!(
        "persistence.sqlite._state.dbfile:refuse_deleted_wal_generation",
        refuse_deleted_wal_generation
    ),
    code!("persistence.sqlite._state.dbfile:_fsync_path", fsync_path),
    code!(
        "persistence.sqlite._state.dbfile:_own_descriptor_for_identity",
        own_descriptor_for_identity
    ),
    code!("persistence.sqlite._state.dbfile:_copy_range", copy_range),
    code!(
        "persistence.sqlite._state.dbfile:_copy_descriptor",
        copy_descriptor
    ),
    code!(
        "persistence.sqlite._state.dbfile:_copy_descriptor.<locals>.<lambda>",
        copy_descriptor_lambda
    ),
    code!(
        "persistence.sqlite._state.dbfile:_copy_main_image",
        copy_main_image
    ),
    code!(
        "persistence.sqlite._state.dbfile:_copy_main_image.<locals>.<lambda>",
        copy_main_image_lambda
    ),
    code!(
        "persistence.sqlite._state.dbfile:_parse_sqlite_header",
        parse_sqlite_header
    ),
    code!(
        "persistence.sqlite._state.dbfile:capture_retired_wal_generation",
        capture_retired_wal_generation
    ),
    code!(
        "persistence.sqlite._state.dbfile:_connect_tracked_db",
        connect_tracked_db
    ),
    code!(
        "persistence.sqlite._state.dbfile:_preopen_header",
        preopen_header
    ),
    code!(
        "persistence.sqlite._state.dbfile:is_zeroed_state_db",
        is_zeroed_state_db
    ),
    code!(
        "persistence.sqlite._state.dbfile:has_invalid_sqlite_header_preopen",
        has_invalid_sqlite_header_preopen
    ),
    code!(
        "persistence.sqlite._state.dbfile:quarantine_cross_process_lock",
        quarantine_cross_process_lock
    ),
    code!(
        "persistence.sqlite._state.dbfile:quarantine_cross_process_lock.<locals>._lock",
        quarantine_cross_process_lock_lock
    ),
    code!(
        "persistence.sqlite._state.dbfile:quarantine_invalid_state_db",
        quarantine_invalid_state_db
    ),
    code!(
        "persistence.sqlite._state.dbfile:quarantine_invalid_state_db.<locals>._do_quarantine",
        quarantine_invalid_state_db_do_quarantine
    ),
    code!(
        "persistence.sqlite._state.dbfile:collect_state_db_stats",
        collect_state_db_stats
    ),
    code!(
        "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._scalar",
        collect_state_db_stats_scalar
    ),
    code!(
        "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._int",
        collect_state_db_stats_int
    ),
    code!(
        "persistence.sqlite._state.dbfile:collect_state_db_stats.<locals>._meta_int",
        collect_state_db_stats_meta_int
    ),
    code!(
        "persistence.sqlite._state.dbfile:count_db_holders",
        count_db_holders
    ),
    code!(
        "persistence.sqlite._state.dbfile:_is_inactive_orphan_desktop_holder",
        is_inactive_orphan_desktop_holder
    ),
    code!(
        "persistence.sqlite._state.dbfile:_concrete_state_db_holder_pids",
        concrete_state_db_holder_pids
    ),
];
