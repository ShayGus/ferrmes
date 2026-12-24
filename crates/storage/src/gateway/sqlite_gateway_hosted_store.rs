//! `persistence.sqlite.gateway._hosted_store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._hosted_store:shared_state_path`
fn shared_state_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        op(
            world,
            Op::Div,
            &call(
                world,
                "persistence.sqlite.gateway._hosted_store:profile_layout_root",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway._hosted_store:Path",
                    Args::new([profile_dir.clone()]),
                )
                .await?]),
            )
            .await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_store:SHARED_STATE_NAME")
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_store:file_identity`
fn file_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut info = Val::None;
        let mut done_1 = block(async {
            info = world.call(&path, "stat", Args::default()).await?;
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
        Ok(Val::tuple([
            call(
                world,
                "builtins:str",
                Args::new([world.call(&path, "resolve", Args::default()).await?]),
            )
            .await?,
            world.get(&info, "st_dev").await?,
            world.get(&info, "st_ino").await?,
        ]))
    })
}

/// `persistence.sqlite.gateway._hosted_store:_file_lock`
fn file_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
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
            .look_up("persistence.sqlite.gateway._hosted_store:_file_locks_guard")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.gateway._hosted_store:_file_locks")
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

/// `persistence.sqlite.gateway._hosted_store:_run_steps`
fn run_steps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path = locals.take("path");
        let steps = locals.take("steps");
        let mut each_1 = Each::of(world, &steps).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let ready = part_3;
            let initialize = part_4;
            if !(world
                .is_true(
                    &world
                        .call(&ready, "__call__", Args::new([conn.clone(), path.clone()]))
                        .await?,
                )
                .await?)
            {
                let mut done_5 = block(async {
                    world
                        .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                        .await?;
                    world
                        .call(
                            &initialize,
                            "__call__",
                            Args::new([conn.clone(), path.clone()]),
                        )
                        .await?;
                    world.call(&conn, "commit", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async {
                            world.call(&conn, "rollback", Args::default()).await?;
                            return Err(error_6.clone());
                        })
                        .await;
                    }
                }
                done_5?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_store:_connect_shared`
fn connect_shared(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        let steps = locals.shared("steps");
        call(world, "persistence.sqlite.gateway._hosted_store:open_db", Args::new([path.get()]).with("db_label", text("shared-state.db (hosted_rooms)")).with("busy_timeout_ms", call(world, "builtins:int", Args::new([op(world, Op::Mul, &world.look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S").await?, &Val::Int(1000)).await?])).await?).with("foreign_keys", Val::Bool(true)).with("wal_lock_retries", world.look_up("persistence.sqlite.gateway._hosted_store:_JOURNAL_MODE_LOCK_RETRIES").await?).with("initialize", world.closure("persistence.sqlite.gateway._hosted_store:_connect_shared.<locals>.<lambda>", &[], connect_shared_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("path", &path), ("steps", &steps)]))).await
    })
}

/// `persistence.sqlite.gateway._hosted_store:_connect_shared.<locals>.<lambda>`
fn connect_shared_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path = locals.shared("path");
        let steps = locals.shared("steps");
        Ok(call(
            world,
            "persistence.sqlite.gateway._hosted_store:_run_steps",
            Args::new([conn.clone(), path.get(), steps.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway._hosted_store:_open_reader`
fn open_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "persistence.sqlite.gateway._hosted_store:open_db",
            Args::new([path.clone()])
                .with("db_label", text("shared-state.db"))
                .with(
                    "busy_timeout_ms",
                    call(
                        world,
                        "builtins:int",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &world
                                .look_up(
                                    "persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S",
                                )
                                .await?,
                            &Val::Int(1000),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with("wal", Val::Bool(false))
                .with("foreign_keys", Val::Bool(true)),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_store:_open_shared_reader`
fn open_shared_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let steps = locals.take("steps");
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_store:_connect_shared",
                        Args::new([path.clone(), steps.clone()]),
                    )
                    .await?,
                    "close",
                    Args::default(),
                )
                .await?;
        }
        let mut conn = call(
            world,
            "persistence.sqlite.gateway._hosted_store:_open_reader",
            Args::new([path.clone()]),
        )
        .await?;
        if !({
            let mut found_1 = true;
            let mut each_3 = Each::of(world, &steps).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let ready = part_5;
                let _unused = part_6;
                if !(world
                    .is_true(
                        &world
                            .call(&ready, "__call__", Args::new([conn.clone(), path.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }) {
            world.call(&conn, "close", Args::default()).await?;
            world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_store:_connect_shared",
                        Args::new([path.clone(), steps.clone()]),
                    )
                    .await?,
                    "close",
                    Args::default(),
                )
                .await?;
            conn = call(
                world,
                "persistence.sqlite.gateway._hosted_store:_open_reader",
                Args::new([path.clone()]),
            )
            .await?;
        }
        Ok(conn.clone())
    })
}

/// `persistence.sqlite.gateway._hosted_store:_open_read_only_reader`
fn open_read_only_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let steps = locals.take("steps");
        let timeout_s = locals.take("timeout_s");
        let conn = call(
            world,
            "sqlite3:connect",
            Args::new([call(
                world,
                "persistence.sqlite.gateway._hosted_store:read_only_db_uri",
                Args::new([path.clone()]),
            )
            .await?])
            .with("uri", Val::Bool(true))
            .with(
                "timeout",
                if timeout_s.is_none() {
                    world
                        .look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S")
                        .await?
                } else {
                    timeout_s.clone()
                },
            ),
        )
        .await?;
        let mut done_1 = block(async {
world.set(&conn, "row_factory", world.look_up("sqlite3:Row").await?).await?;
if !({ let mut found_3 = true;
let mut each_5 = Each::of(world, &steps).await?;
'search_4: while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
let ready = part_7;
let _unused = part_8;
if !(world.is_true(&world.call(&ready, "__call__", Args::new([conn.clone(), path.clone()])).await?).await?) {
found_3 = false;
break 'search_4;
}
}
found_3 }) {
return Err(raised(world, &call(world, "persistence.sqlite.gateway._hosted_store:PermanentStoreError", Args::new([{ let mut shown_2 = String::new();
shown_2 += &shown(world, &path, ' ', "").await?;
shown_2.push_str(" is not set up for this version; a read-only store handle never migrates it");
Val::from(shown_2) }])).await?).await);
}
Ok(Flow::Next)
}).await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world.call(&conn, "close", Args::default()).await?;
                    return Err(error_9.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles.__init__`
fn hosted_files_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        let steps = locals.take("steps");
        world.set(&this, "_store", store.clone()).await?;
        world.set(&this, "_steps", steps.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles.path`
fn hosted_files_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        world
            .call(
                &world.get(&this, "_store").await?,
                "require_open",
                Args::default(),
            )
            .await?;
        if equal(world, &placement, &text("profile")).await? {
            return call(
                world,
                "persistence.sqlite.gateway._hosted_store:Path",
                Args::new([world.get(&this, "_store.store_path").await?]),
            )
            .await;
        }
        if equal(world, &placement, &text("shared")).await? {
            return call(
                world,
                "persistence.sqlite.gateway._hosted_store:shared_state_path",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "persistence.sqlite.gateway._hosted_store:Path",
                            Args::new([world.get(&this, "_store.store_path").await?]),
                        )
                        .await?,
                        "parent",
                    )
                    .await?]),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("unknown hosted-room placement ");
                    shown_1 += &shown(world, &placement, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles.attachment_root`
fn hosted_files_attachment_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        op(
            world,
            Op::Div,
            &world
                .get(
                    &world
                        .call(&this, "path", Args::new([placement.clone()]))
                        .await?,
                    "parent",
                )
                .await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_store:ATTACHMENT_DIR_NAME")
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles.refuse_read_only`
fn hosted_files_refuse_read_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_store.read_only").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_store:PermanentStoreError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("hosted-room write refused: the store handle for ");
                        shown_1 += &shown(
                            world,
                            &world.get(&this, "_store.store_path").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" is read-only");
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

/// `persistence.sqlite.gateway._hosted_store:HostedFiles._prepare_profile`
fn hosted_files_prepare_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let initialize = Shared::of(Val::None);
        let mut conn = Val::None;
        let mut current = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "_steps").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let ready = part_3;
            initialize.set(part_4);
            let scope_5 = world
                .call(
                    &holder.get(),
                    "_read_ctx_with_timeout",
                    Args::new([world
                        .look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S")
                        .await?]),
                )
                .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                conn = entered_7;
                current = world
                    .call(
                        &ready,
                        "__call__",
                        Args::new([conn.clone(), world.get(&holder.get(), "db_path").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            if !world.is_true(&current).await? {
                world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.gateway._hosted_store:HostedFiles._prepare_profile.<locals>.<lambda>", &[], hosted_files_prepare_profile_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("initialize", &initialize)])]).with("patience_s", world.look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S").await?)).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles._prepare_profile.<locals>.<lambda>`
fn hosted_files_prepare_profile_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let initialize = locals.shared("initialize");
        Ok(world
            .call(
                &initialize.get(),
                "__call__",
                Args::new([conn.clone(), world.get(&holder.get(), "db_path").await?]),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway._hosted_store:HostedFiles._hosted_write`
fn hosted_files_hosted_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let fn_ = locals.take("fn");
        let immediate = locals.take("immediate");
        world
            .call(&this, "refuse_read_only", Args::default())
            .await?;
        if equal(world, &placement, &text("profile")).await? {
            world
                .call(&this, "_prepare_profile", Args::default())
                .await?;
            return world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([fn_.clone()]).with(
                        "patience_s",
                        world
                            .look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S")
                            .await?,
                    ),
                )
                .await;
        }
        let path = world
            .call(&this, "path", Args::new([placement.clone()]))
            .await?;
        let lock = call(
            world,
            "persistence.sqlite.gateway._hosted_store:_file_lock",
            Args::new([path.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &lock,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            world
                                .look_up(
                                    "persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S",
                                )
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
                    "persistence.sqlite.gateway._hosted_store:StoreContention",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("another write in this process held ");
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        shown_1.push_str(" for ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up(
                                    "persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S",
                                )
                                .await?,
                            ' ',
                            "g",
                        )
                        .await?;
                        shown_1.push_str(" s");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.gateway._hosted_store:closing",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway._hosted_store:_connect_shared",
                    Args::new([path.clone(), world.get(&this, "_steps").await?]),
                )
                .await?]),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                if world.is_true(&immediate).await? {
                    world
                        .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                        .await?;
                }
                let scope_6 = conn.clone();
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&fn_, "__call__", Args::new([conn.clone()]))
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
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&lock, "release", Args::default()).await?;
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

/// `persistence.sqlite.gateway._hosted_store:HostedFiles._hosted_read`
fn hosted_files_hosted_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let fn_ = locals.take("fn");
        let mut conn = Val::None;
        if equal(world, &placement, &text("profile")).await? {
            world
                .call(&this, "_prepare_profile", Args::default())
                .await?;
            let scope_1 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx_with_timeout",
                    Args::new([world
                        .look_up("persistence.sqlite.gateway._hosted_store:HOSTED_PATIENCE_S")
                        .await?]),
                )
                .await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                conn = entered_3;
                return Ok(Flow::Return(
                    world
                        .call(&fn_, "__call__", Args::new([conn.clone()]))
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let open_reader = if world
            .is_true(&world.get(&this, "_store.read_only").await?)
            .await?
        {
            world
                .look_up("persistence.sqlite.gateway._hosted_store:_open_read_only_reader")
                .await?
        } else {
            world
                .look_up("persistence.sqlite.gateway._hosted_store:_open_shared_reader")
                .await?
        };
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway._hosted_store:closing",
            Args::new([world
                .call(
                    &open_reader,
                    "__call__",
                    Args::new([
                        world
                            .call(&this, "path", Args::new([placement.clone()]))
                            .await?,
                        world.get(&this, "_steps").await?,
                    ]),
                )
                .await?]),
        )
        .await?;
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._hosted_store:shared_state_path",
        shared_state_path
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:file_identity",
        file_identity
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_file_lock",
        file_lock
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_run_steps",
        run_steps
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_connect_shared",
        connect_shared
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_connect_shared.<locals>.<lambda>",
        connect_shared_lambda
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_open_reader",
        open_reader
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_open_shared_reader",
        open_shared_reader
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:_open_read_only_reader",
        open_read_only_reader
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles.__init__",
        hosted_files_init
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles.path",
        hosted_files_path
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles.attachment_root",
        hosted_files_attachment_root
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles.refuse_read_only",
        hosted_files_refuse_read_only
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles._prepare_profile",
        hosted_files_prepare_profile
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles._prepare_profile.<locals>.<lambda>",
        hosted_files_prepare_profile_lambda
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles._hosted_write",
        hosted_files_hosted_write
    ),
    code!(
        "persistence.sqlite.gateway._hosted_store:HostedFiles._hosted_read",
        hosted_files_hosted_read
    ),
];
