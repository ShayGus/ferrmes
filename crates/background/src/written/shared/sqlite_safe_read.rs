//! `hermes_cli.sqlite_safe_read` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.sqlite_safe_read:_key`
fn key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.sqlite_safe_read:Path",
                                Args::new([path.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                    ));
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

/// `hermes_cli.sqlite_safe_read:_canonical_db_path`
fn canonical_db_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut row = Val::None;
        let mut done_1 = block(async {
            row = world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([text("PRAGMA database_list")]))
                        .await?,
                    "fetchone",
                    Args::default(),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&row).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([row.clone()])).await?,
                &Val::Int(3),
                std::cmp::Ordering::is_lt,
            )
            .await?)
            || !(world
                .is_true(&item(world, &row, &Val::Int(2)).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.sqlite_safe_read:_key",
            Args::new([item(world, &row, &Val::Int(2)).await?]),
        )
        .await
    })
}

/// `hermes_cli.sqlite_safe_read:track_connection`
fn track_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.sqlite_safe_read:_track_key",
                Args::new([call(
                    world,
                    "hermes_cli.sqlite_safe_read:_key",
                    Args::new([path.clone()]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_track_key`
fn track_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let delta = locals.take("delta");
        let remaining = op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.sqlite_safe_read:_live_connections")
                        .await?,
                    "get",
                    Args::new([key.clone(), Val::Int(0)]),
                )
                .await?,
            &delta,
        )
        .await?;
        if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            let new_1 = remaining.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.sqlite_safe_read:_live_connections")
                    .await?,
                &key,
                new_1,
            )
            .await?;
        } else {
            world
                .call(
                    &world
                        .look_up("hermes_cli.sqlite_safe_read:_live_connections")
                        .await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:untrack_connection`
fn untrack_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.sqlite_safe_read:_track_key",
                Args::new([
                    call(
                        world,
                        "hermes_cli.sqlite_safe_read:_key",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    Val::Int(-1),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_apply_releases`
fn apply_releases(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        while world
            .is_true(
                &world
                    .look_up("hermes_cli.sqlite_safe_read:_released")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.sqlite_safe_read:_track_key",
                Args::new([
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.sqlite_safe_read:_released")
                                .await?,
                            "popleft",
                            Args::default(),
                        )
                        .await?,
                    Val::Int(-1),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_ReleaseOnClose.__init__`
fn release_on_close_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world.set(&this, "key", key.clone()).await?;
        world.set(&this, "armed", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_ReleaseOnClose.__call__`
fn release_on_close_call(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.sqlite_safe_read:_ReleaseOnClose.__del__`
fn release_on_close_del(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "armed").await?).await?
            && (!world
                .look_up("hermes_cli.sqlite_safe_read:_released")
                .await?
                .is_none())
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.sqlite_safe_read:_released")
                        .await?,
                    "append",
                    Args::new([world.get(&this, "key").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_live_main_key`
fn live_main_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        call(
            world,
            "hermes_cli.sqlite_safe_read:_apply_releases",
            Args::default(),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.sqlite_safe_read:_live_connections")
                .await?,
            &key,
        )
        .await?
        {
            return Ok(key.clone());
        }
        let mut each_1 = Each::of(world, &Val::tuple([text("-wal"), text("-shm")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let suffix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&key, "endswith", Args::new([suffix.clone()]))
                        .await?,
                )
                .await?
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.sqlite_safe_read:_live_connections")
                        .await?,
                    &item(
                        world,
                        &key,
                        &slice(
                            world,
                            Val::None,
                            negative(
                                world,
                                &call(world, "builtins:len", Args::new([suffix.clone()])).await?,
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?)
            {
                return item(
                    world,
                    &key,
                    &slice(
                        world,
                        Val::None,
                        negative(
                            world,
                            &call(world, "builtins:len", Args::new([suffix.clone()])).await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:has_live_connection`
fn has_live_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let key = call(
            world,
            "hermes_cli.sqlite_safe_read:_key",
            Args::new([path.clone()]),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !call(
                    world,
                    "hermes_cli.sqlite_safe_read:_live_main_key",
                    Args::new([key.clone()]),
                )
                .await?
                .is_none(),
            )));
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

/// `hermes_cli.sqlite_safe_read:_TrackingMixin.close`
fn tracking_mixin_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &call(
                        world,
                        "builtins:super",
                        Args::new([
                            world.class_value("hermes_cli.sqlite_safe_read:_TrackingMixin"),
                            this.clone(),
                        ]),
                    )
                    .await?,
                    "close",
                    Args::default(),
                )
                .await?;
            world.set(&this, "_hermes_tracked_path", Val::None).await?;
            call(
                world,
                "hermes_cli.sqlite_safe_read:_apply_releases",
                Args::default(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:_tracking_factory`
fn tracking_factory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let factory = locals.take("factory");
        if is_same(&factory, &world.look_up("sqlite3:Connection").await?) {
            return world
                .look_up("hermes_cli.sqlite_safe_read:TrackedConnection")
                .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:issubclass",
                    Args::new([
                        factory.clone(),
                        world
                            .look_up("hermes_cli.sqlite_safe_read:_TrackingMixin")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(factory.clone());
        }
        let mut cached = world
            .call(
                &world
                    .look_up("hermes_cli.sqlite_safe_read:_tracked_factory_cache")
                    .await?,
                "get",
                Args::new([factory.clone()]),
            )
            .await?;
        if cached.is_none() {
            cached = call(
                world,
                "builtins:type",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("Tracked");
                        shown_1 +=
                            &shown(world, &world.get(&factory, "__name__").await?, ' ', "").await?;
                        Val::from(shown_1)
                    },
                    Val::tuple([
                        world
                            .look_up("hermes_cli.sqlite_safe_read:_TrackingMixin")
                            .await?,
                        factory.clone(),
                    ]),
                    NewDict::default().done(),
                ]),
            )
            .await?;
            let new_2 = cached.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.sqlite_safe_read:_tracked_factory_cache")
                    .await?,
                &factory,
                new_2,
            )
            .await?;
        }
        Ok(cached.clone())
    })
}

/// `hermes_cli.sqlite_safe_read:connect_tracked`
fn connect_tracked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let tracking_path = locals.take("tracking_path");
        let connect_fn = locals.take("connect_fn");
        let kwargs = locals.take("kwargs");
        let opener = if !connect_fn.is_none() {
            connect_fn.clone()
        } else {
            world.look_up("sqlite3:connect").await?
        };
        put_item(
            world,
            &kwargs,
            &text("factory"),
            call(
                world,
                "hermes_cli.sqlite_safe_read:_tracking_factory",
                Args::new([world
                    .call(
                        &kwargs,
                        "get",
                        Args::new([text("factory"), world.look_up("sqlite3:Connection").await?]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut conn = world
                .call(
                    &opener,
                    "__call__",
                    Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?])
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            let mut done_3 = block(async {
                let resolved = if !tracking_path.is_none() {
                    call(
                        world,
                        "hermes_cli.sqlite_safe_read:_key",
                        Args::new([tracking_path.clone()]),
                    )
                    .await?
                } else {
                    call(
                        world,
                        "hermes_cli.sqlite_safe_read:_canonical_db_path",
                        Args::new([conn.clone()]),
                    )
                    .await?
                };
                if resolved.is_none() {
                    return Ok(Flow::Return(conn.clone()));
                }
                if !(world
                    .is_instance(
                        &conn,
                        &world
                            .look_up("hermes_cli.sqlite_safe_read:_TrackingMixin")
                            .await?,
                    )
                    .await?)
                {
                    conn = call(
                        world,
                        "hermes_cli.sqlite_safe_read:_retrofit_tracking",
                        Args::new([conn.clone(), resolved.clone()]),
                    )
                    .await?;
                }
                call(
                    world,
                    "hermes_cli.sqlite_safe_read:_track_key",
                    Args::new([resolved.clone()]),
                )
                .await?;
                let release = call(
                    world,
                    "hermes_cli.sqlite_safe_read:_ReleaseOnClose",
                    Args::new([resolved.clone()]),
                )
                .await?;
                let mut done_4 = block(async {
                    let before =
                        call(world, "sys:getrefcount", Args::new([release.clone()])).await?;
                    world
                        .call(
                            &conn,
                            "create_function",
                            Args::new([
                                world
                                    .look_up("hermes_cli.sqlite_safe_read:_RELEASE_FUNCTION")
                                    .await?,
                                Val::Int(0),
                                release.clone(),
                            ]),
                        )
                        .await?;
                    if equal(
                        world,
                        &call(world, "sys:getrefcount", Args::new([release.clone()])).await?,
                        &before,
                    )
                    .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "sqlite3:ProgrammingError",
                                Args::new([text(
                                    "connection factory did not register the release function",
                                )]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                        done_4 = block(async {
                            call(
                                world,
                                "hermes_cli.sqlite_safe_read:_track_key",
                                Args::new([resolved.clone(), Val::Int(-1)]),
                            )
                            .await?;
                            return Err(error_5.clone());
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                world.set(&release, "armed", Val::Bool(true)).await?;
                let tracked = conn.clone();
                world
                    .set(&tracked, "_hermes_tracked_path", resolved.clone())
                    .await?;
                return Ok(Flow::Return(conn.clone()));
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        let mut done_7 = block(async {
                            call(world, "sqlite3:Connection.close", Args::new([conn.clone()]))
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_8) = &done_7 {
                            let error_8 = error_8.clone();
                            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                                done_7 = block(async { Ok(Flow::Next) }).await;
                            }
                        }
                        match done_7? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        return Err(error_6.clone());
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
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

/// `hermes_cli.sqlite_safe_read:_retrofit_tracking`
fn retrofit_tracking(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let resolved = locals.take("resolved");
        let cls = call(world, "builtins:type", Args::new([conn.clone()])).await?;
        let mut done_1 = block(async {
            world
                .set(
                    &conn,
                    "__class__",
                    call(
                        world,
                        "hermes_cli.sqlite_safe_read:_tracking_factory",
                        Args::new([cls.clone()]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Flow::Return(conn.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "hermes_cli.sqlite_safe_read:UntrackableConnectionError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("connection to ");
shown_3 += &shown(world, &resolved, ' ', "").await?;
shown_3.push_str(" uses factory ");
shown_3 += &shown(world, &world.get(&cls, "__name__").await?, ' ', "").await?;
shown_3.push_str(", which cannot release its tracking entry on close; byte-probe safety for this database would be silently lost");
Val::from(shown_3) }])).await?, &exc).await);
}).await;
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

/// `hermes_cli.sqlite_safe_read:page_count_bytes`
fn page_count_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            let page_count = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA page_count")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            let page_size = item(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([text("PRAGMA page_size")]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Mul,
                    &call(world, "builtins:int", Args::new([page_count.clone()])).await?,
                    &call(world, "builtins:int", Args::new([page_size.clone()])).await?,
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
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.sqlite_safe_read:logger").await?,
                            "debug",
                            Args::new([text("page_count/page_size unavailable: %s"), exc.clone()]),
                        )
                        .await?;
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

/// `hermes_cli.sqlite_safe_read:file_length_matches_header`
fn file_length_matches_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path_str = call(
            world,
            "hermes_cli.sqlite_safe_read:_canonical_db_path",
            Args::new([conn.clone()]),
        )
        .await?;
        if path_str.is_none() {
            return Ok(Val::None);
        }
        let logical = call(
            world,
            "hermes_cli.sqlite_safe_read:page_count_bytes",
            Args::new([conn.clone()]),
        )
        .await?;
        if !world.is_true(&logical).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &call(world, "posixpath:getsize", Args::new([path_str.clone()])).await?,
                    &logical,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            )));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_safe_read:read_header_bytes_preopen`
fn read_header_bytes_preopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let length = locals.take("length");
        let force = locals.take("force");
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if !world.is_true(&force).await? && (!call(world, "hermes_cli.sqlite_safe_read:_live_main_key", Args::new([call(world, "hermes_cli.sqlite_safe_read:_key", Args::new([path.clone()])).await?])).await?.is_none()) {
world.call(&world.look_up("hermes_cli.sqlite_safe_read:logger").await?, "debug", Args::new([text("refusing byte-level read of %s: a live connection exists in this process and close() would cancel its POSIX locks"), path.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
let mut done_3 = block(async {
let scope_4 = call(world, "builtins:open", Args::new([path.clone(), text("rb")])).await?;
let entered_6 = enter(world, &scope_4).await?;
let done_5 = block(async {
let handle = entered_6;
return Ok(Flow::Return(world.call(&handle, "read", Args::new([length.clone()])).await?));
}).await;
match leave(world, &scope_4, done_5).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_3 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
done_3 = block(async {
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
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

/// `hermes_cli.sqlite_safe_read:offline_file_access`
fn offline_file_access(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let what = locals.take("what");
        let scope_1 = world
            .look_up("hermes_cli.sqlite_safe_read:_live_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let main = call(world, "hermes_cli.sqlite_safe_read:_live_main_key", Args::new([call(world, "hermes_cli.sqlite_safe_read:_key", Args::new([path.clone()])).await?])).await?;
if !main.is_none() {
let subject = if equal(world, &main, &call(world, "hermes_cli.sqlite_safe_read:_key", Args::new([path.clone()])).await?).await? { text("it") } else { { let mut shown_3 = String::new();
shown_3.push_str("its main database ");
shown_3 += &shown(world, &main, ' ', "").await?;
Val::from(shown_3) } };
return Err(raised(world, &call(world, "hermes_cli.sqlite_safe_read:LiveConnectionError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Refusing to ");
shown_4 += &shown(world, &what, ' ', "").await?;
shown_4.push_str(" ");
shown_4 += &shown(world, &path, ' ', "").await?;
shown_4.push_str(": a connection to ");
shown_4 += &shown(world, &subject, ' ', "").await?;
shown_4.push_str(" is still open in this process, and raw file access would cancel that connection's POSIX advisory locks. Close all database handles (stop the gateway/dashboard) and retry.");
Val::from(shown_4) }])).await?).await);
}
locals.give(Val::None).await?;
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.sqlite_safe_read:_key", key),
    code!(
        "hermes_cli.sqlite_safe_read:_canonical_db_path",
        canonical_db_path
    ),
    code!(
        "hermes_cli.sqlite_safe_read:track_connection",
        track_connection
    ),
    code!("hermes_cli.sqlite_safe_read:_track_key", track_key),
    code!(
        "hermes_cli.sqlite_safe_read:untrack_connection",
        untrack_connection
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_apply_releases",
        apply_releases
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_ReleaseOnClose.__init__",
        release_on_close_init
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_ReleaseOnClose.__call__",
        release_on_close_call
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_ReleaseOnClose.__del__",
        release_on_close_del
    ),
    code!("hermes_cli.sqlite_safe_read:_live_main_key", live_main_key),
    code!(
        "hermes_cli.sqlite_safe_read:has_live_connection",
        has_live_connection
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_TrackingMixin.close",
        tracking_mixin_close
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_tracking_factory",
        tracking_factory
    ),
    code!(
        "hermes_cli.sqlite_safe_read:connect_tracked",
        connect_tracked
    ),
    code!(
        "hermes_cli.sqlite_safe_read:_retrofit_tracking",
        retrofit_tracking
    ),
    code!(
        "hermes_cli.sqlite_safe_read:page_count_bytes",
        page_count_bytes
    ),
    code!(
        "hermes_cli.sqlite_safe_read:file_length_matches_header",
        file_length_matches_header
    ),
    code!(
        "hermes_cli.sqlite_safe_read:read_header_bytes_preopen",
        read_header_bytes_preopen
    ),
    code!(
        "hermes_cli.sqlite_safe_read:offline_file_access",
        offline_file_access
    ),
];
