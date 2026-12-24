//! `persistence.sqlite._state.write` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.write:WriterMutexTimeout.__init__`
fn writer_mutex_timeout_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.sqlite._state.write:WriterMutexTimeout"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]),
            )
            .await?;
        world
            .set(
                &this,
                "sqlite_errorcode",
                world.look_up("sqlite3:SQLITE_BUSY").await?,
            )
            .await?;
        world
            .set(&this, "sqlite_errorname", text("SQLITE_BUSY"))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.write:write_site`
fn write_site(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let mut caller = Val::None;
        let mut frame = Val::None;
        let mut done_1 = block(async {
            frame = call(world, "sys:_getframe", Args::new([Val::Int(2)])).await?;
            if (contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.write:_WRAPPER_NAMES")
                    .await?,
                &world.get(&frame, "f_code.co_name").await?,
            )
            .await?)
                && (!world.get(&frame, "f_back").await?.is_none())
            {
                frame = world.get(&frame, "f_back").await?;
            }
            caller = world.get(&frame, "f_code").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    frame = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            frame = Val::None;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::tuple([
            caller.clone(),
            call(
                world,
                "builtins:getattr",
                Args::new([fn_.clone(), text("__code__"), Val::None]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite._state.write:read_site`
fn read_site(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut caller = Val::None;
        let mut frame = Val::None;
        let mut done_1 = block(async {
            frame = call(world, "sys:_getframe", Args::new([Val::Int(1)])).await?;
            while !frame.is_none()
                && (contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.write:_READ_WRAPPER_NAMES")
                        .await?,
                    &world.get(&frame, "f_code.co_name").await?,
                )
                .await?)
            {
                frame = world.get(&frame, "f_back").await?;
            }
            if !frame.is_none() {
                caller = world.get(&frame, "f_code").await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    caller = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            frame = Val::None;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::tuple([caller.clone(), Val::None]))
    })
}

/// `persistence.sqlite._state.write:_describe_code`
fn describe_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let module = world
            .call(
                &item(
                    world,
                    &world
                        .call(
                            &{
                                let first_1 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([code_.clone(), text("co_filename"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("?")
                                }
                            },
                            "rsplit",
                            Args::new([text("/"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
                "removesuffix",
                Args::new([text(".py")]),
            )
            .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &module, ' ', "").await?;
            shown_2.push_str(":");
            shown_2 += &shown(
                world,
                &{
                    let first_3 = call(
                        world,
                        "builtins:getattr",
                        Args::new([code_.clone(), text("co_qualname"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([code_.clone(), text("co_name"), text("?")]),
                        )
                        .await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite._state.write:describe_site`
fn describe_site(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let site = locals.take("site");
        if !(world
            .is_instance(&site, &world.name("builtins:tuple")?)
            .await?)
        {
            return Ok(text("?"));
        }
        let [part_1, part_2] = unpack(world, &site).await?;
        let caller = part_1;
        let callback = part_2;
        let parts = list({
            let mut all_3 = Vec::new();
            let mut each_4 =
                Each::of(world, &Val::tuple([caller.clone(), callback.clone()])).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let code_ = thing_5;
                if !!code_.is_none() {
                    continue;
                }
                all_3.push(
                    call(
                        world,
                        "persistence.sqlite._state.write:_describe_code",
                        Args::new([code_.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        });
        Ok({
            let first_6 = world
                .call(&text(" -> "), "join", Args::new([parts.clone()]))
                .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                text("?")
            }
        })
    })
}

/// `persistence.sqlite._state.write:writer_mutex_until`
fn writer_mutex_until(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let deadline = locals.take("deadline");
        let db = locals.take("db");
        let site = locals.take("site");
        if !(world
            .is_true(
                &world
                    .call(
                        &lock,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    op(
                                        world,
                                        Op::Sub,
                                        &deadline,
                                        &call(world, "time:monotonic", Args::default()).await?,
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            if !db.is_none() {
                call(
                    world,
                    "persistence.sqlite._state.write:_log_writer_owner",
                    Args::new([db.clone(), site.clone()]),
                )
                .await?;
            }
            return Err(raised(world, &call(world, "persistence.sqlite._state.write:WriterMutexTimeout", Args::new([text("database is locked (in-process state.db writer mutex exceeded write patience)")])).await?).await);
        }
        if !db.is_none() {
            world
                .set(
                    &db,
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
        }
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if !db.is_none() {
                world.set(&db, "_writer_owner", Val::None).await?;
            }
            world.call(&lock, "release", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.write:_log_writer_owner`
fn log_writer_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let waiter_site = locals.take("waiter_site");
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([db.clone(), text("db_path"), text("?")]),
            )
            .await?]),
        )
        .await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        let scope_1 = world
            .look_up("persistence.sqlite._state.write:_owner_log_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.write:_owner_logged_at")
                                .await?,
                            "get",
                            Args::new([
                                key.clone(),
                                negative(
                                    world,
                                    &world
                                        .look_up(
                                            "persistence.sqlite._state.write:_OWNER_LOG_INTERVAL_S",
                                        )
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?,
                &world
                    .look_up("persistence.sqlite._state.write:_OWNER_LOG_INTERVAL_S")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let new_3 = now.clone();
            put_item(
                world,
                &world
                    .look_up("persistence.sqlite._state.write:_owner_logged_at")
                    .await?,
                &key,
                new_3,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let owner = call(
            world,
            "builtins:getattr",
            Args::new([db.clone(), text("_writer_owner"), Val::None]),
        )
        .await?;
        let mut holder = Val::None;
        if owner.is_none() {
            holder = text(
                "an untracked holder (a read served on the writer connection, a checkpoint or maintenance)",
            );
        } else {
            let [part_4, part_5, part_6] = unpack(world, &owner).await?;
            let name = part_4;
            let site = part_5;
            let since = part_6;
            holder = {
                let mut shown_7 = String::new();
                shown_7.push_str("thread ");
                shown_7 += &shown(world, &name, 'r', "").await?;
                shown_7.push_str(" in ");
                shown_7 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._state.write:describe_site",
                        Args::new([site.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" (held for ");
                shown_7 +=
                    &shown(world, &op(world, Op::Sub, &now, &since).await?, ' ', ".1f").await?;
                shown_7.push_str("s)");
                Val::from(shown_7)
            };
        }
        world.call(&world.look_up("persistence.sqlite._state.write:logger").await?, "warning", Args::new([text("%s: in-process writer mutex unavailable within write patience for %s on thread %r; held by %s. Not a foreign SQLite writer; the refused write is retried or deferred by its caller. Logged at most once per %.0fs per database."), call(world, "builtins:getattr", Args::new([call(world, "builtins:getattr", Args::new([db.clone(), text("db_path"), Val::None])).await?, text("name"), key.clone()])).await?, call(world, "persistence.sqlite._state.write:describe_site", Args::new([waiter_site.clone()])).await?, world.get(&call(world, "threading:current_thread", Args::default()).await?, "name").await?, holder.clone(), world.look_up("persistence.sqlite._state.write:_OWNER_LOG_INTERVAL_S").await?])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.write:maintain_after_commit`
fn maintain_after_commit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let own_1 = db.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "_write_count").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "_write_count", new).await?;
        if equal(
            world,
            &op(
                world,
                Op::Mod,
                &world.get(&db, "_write_count").await?,
                &world.get(&db, "_CHECKPOINT_EVERY_N_WRITES").await?,
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            world
                .call(&db, "_try_wal_checkpoint", Args::default())
                .await?;
        }
        if equal(
            world,
            &op(
                world,
                Op::Mod,
                &world.get(&db, "_write_count").await?,
                &world.get(&db, "_FTS_MERGE_EVERY_N_WRITES").await?,
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            world
                .call(&db, "_try_incremental_merge_fts", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.write:WriterMutexTimeout.__init__",
        writer_mutex_timeout_init
    ),
    code!("persistence.sqlite._state.write:write_site", write_site),
    code!("persistence.sqlite._state.write:read_site", read_site),
    code!(
        "persistence.sqlite._state.write:_describe_code",
        describe_code
    ),
    code!(
        "persistence.sqlite._state.write:describe_site",
        describe_site
    ),
    code!(
        "persistence.sqlite._state.write:writer_mutex_until",
        writer_mutex_until
    ),
    code!(
        "persistence.sqlite._state.write:_log_writer_owner",
        log_writer_owner
    ),
    code!(
        "persistence.sqlite._state.write:maintain_after_commit",
        maintain_after_commit
    ),
];
