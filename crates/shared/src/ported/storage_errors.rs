//! `storage_errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `storage_errors:is_malformed_db_error`
fn is_malformed_db_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("storage_errors:_MALFORMED_DB_MARKERS")
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let marker = thing_4;
                        if (contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &marker,
                        )
                        .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `storage_errors:_sqlite_primary_code`
fn sqlite_primary_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        let code_ = call(
            world,
            "builtins:getattr",
            Args::new([exc_or_str.clone(), text("sqlite_errorcode"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&code_, &world.name("builtins:int")?)
                .await?
            {
                op(world, Op::And, &code_, &Val::Int(255)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `storage_errors:is_sqlite_lock_error`
fn is_sqlite_lock_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        let code_ = call(
            world,
            "storage_errors:_sqlite_primary_code",
            Args::new([exc_or_str.clone()]),
        )
        .await?;
        if !code_.is_none() {
            return Ok(Val::Bool(
                contains(
                    world,
                    &world.look_up("storage_errors:_SQLITE_LOCK_CODES").await?,
                    &code_,
                )
                .await?,
            ));
        }
        let text_ = world
            .call(
                &call(world, "builtins:str", Args::new([exc_or_str.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            (contains(world, &text_, &text("locked")).await?)
                || (contains(world, &text_, &text("busy")).await?),
        ))
    })
}

/// `storage_errors:_typed_cause`
fn typed_cause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        if world
            .is_instance(
                &exc_or_str,
                &world.look_up("storage_errors:PersistenceError").await?,
            )
            .await?
            && (!equal(
                world,
                &world.get(&exc_or_str, "cause").await?,
                &text("unknown"),
            )
            .await?)
        {
            return world.get(&exc_or_str, "cause").await;
        }
        Ok(Val::None)
    })
}

/// `storage_errors:is_lock_contention`
fn is_lock_contention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        if world
            .is_instance(
                &exc_or_str,
                &world.look_up("storage_errors:StoreContention").await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !call(
            world,
            "storage_errors:_typed_cause",
            Args::new([exc_or_str.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "storage_errors:is_sqlite_lock_error",
            Args::new([exc_or_str.clone()]),
        )
        .await
    })
}

/// `storage_errors:is_disk_full_error`
fn is_disk_full_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if exc.is_none() {
            return Ok(Val::Bool(false));
        }
        if world
            .is_instance(&exc, &world.look_up("storage_errors:DiskFull").await?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_instance(&exc, &world.name("builtins:OSError")?)
            .await?
            && (contains(
                world,
                &world.look_up("storage_errors:_DISK_FULL_ERRNOS").await?,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([exc.clone(), text("errno"), Val::None]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let lowered = world
            .call(
                &if world
                    .is_instance(&exc, &world.name("builtins:str")?)
                    .await?
                {
                    exc.clone()
                } else {
                    call(world, "builtins:str", Args::new([exc.clone()])).await?
                },
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world.look_up("storage_errors:_DISK_FULL_MARKERS").await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let marker = thing_4;
                if (contains(world, &lowered, &marker).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `storage_errors:is_fts_scoped_corruption_error`
fn is_fts_scoped_corruption_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        if exc_or_str.is_none() {
            return Ok(Val::Bool(false));
        }
        let code_ = call(
            world,
            "builtins:getattr",
            Args::new([exc_or_str.clone(), text("sqlite_errorcode"), Val::None]),
        )
        .await?;
        if !code_.is_none() {
            return Ok(Val::Bool(
                equal(
                    world,
                    &code_,
                    &world.look_up("storage_errors:SQLITE_CORRUPT_VTAB").await?,
                )
                .await?,
            ));
        }
        let text_ = world
            .call(
                &if world
                    .is_instance(&exc_or_str, &world.name("builtins:str")?)
                    .await?
                {
                    exc_or_str.clone()
                } else {
                    call(world, "builtins:str", Args::new([exc_or_str.clone()])).await?
                },
                "lower",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("storage_errors:_FTS_OBJECT_RE").await?,
                        "search",
                        Args::new([text_.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("fts5:")]))
                    .await?,
            )
            .await?
            && (contains(world, &text_, &text("corrupt")).await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("storage_errors:_DB_CORRUPTION_MARKERS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let marker = thing_4;
                if (contains(world, &text_, &marker).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `storage_errors:classify_persistence_error`
fn classify_persistence_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        if exc_or_str.is_none() {
            return Ok(text("unknown"));
        }
        let mut cause = call(
            world,
            "storage_errors:_typed_cause",
            Args::new([exc_or_str.clone()]),
        )
        .await?;
        if !cause.is_none() {
            return Ok(cause.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "storage_errors:is_fts_scoped_corruption_error",
                    Args::new([exc_or_str.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("fts_index"));
        }
        if contains(
            world,
            &world.look_up("storage_errors:_SQLITE_LOCK_CODES").await?,
            &call(
                world,
                "storage_errors:_sqlite_primary_code",
                Args::new([exc_or_str.clone()]),
            )
            .await?,
        )
        .await?
        {
            return Ok(text("locked"));
        }
        if equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([exc_or_str.clone(), text("sqlite_errorcode"), Val::None]),
            )
            .await?,
            &world
                .look_up("sqlite3:SQLITE_CONSTRAINT_FOREIGNKEY")
                .await?,
        )
        .await?
        {
            return Ok(text("session_row_missing"));
        }
        let text_ = world
            .call(
                &call(world, "builtins:str", Args::new([exc_or_str.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("storage_errors:_PERSISTENCE_CAUSE_BY_PHRASE")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let markers = part_3;
            cause = part_4;
            if {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &markers).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let marker = thing_8;
                    if (contains(world, &text_, &marker).await?) {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            } {
                return Ok(cause.clone());
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "storage_errors:is_disk_full_error",
                    Args::new([exc_or_str.clone()]),
                )
                .await?,
            )
            .await?
            || {
                let mut found_9 = false;
                let mut each_11 = Each::of(
                    world,
                    &Val::tuple([text("disk"), text("readonly"), text("read-only")]),
                )
                .await?;
                'search_10: while let Some(thing_12) = each_11.next(world).await? {
                    let m = thing_12;
                    if (contains(world, &text_, &m).await?) {
                        found_9 = true;
                        break 'search_10;
                    }
                }
                found_9
            }
        {
            return Ok(text("disk"));
        }
        Ok(text("unknown"))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "storage_errors:is_malformed_db_error",
        is_malformed_db_error
    ),
    code!("storage_errors:_sqlite_primary_code", sqlite_primary_code),
    code!("storage_errors:is_sqlite_lock_error", is_sqlite_lock_error),
    code!("storage_errors:_typed_cause", typed_cause),
    code!("storage_errors:is_lock_contention", is_lock_contention),
    code!("storage_errors:is_disk_full_error", is_disk_full_error),
    code!(
        "storage_errors:is_fts_scoped_corruption_error",
        is_fts_scoped_corruption_error
    ),
    code!(
        "storage_errors:classify_persistence_error",
        classify_persistence_error
    ),
];
