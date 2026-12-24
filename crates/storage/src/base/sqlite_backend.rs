//! `persistence.sqlite._backend` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._backend:register_repository`
fn register_repository(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attribute = locals.take("attribute");
        let factory = locals.take("factory");
        let capabilities = locals.take("capabilities");
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite._backend:CAPABILITY_ATTRIBUTES")
                .await?,
            &attribute,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown capability attribute ");
                        shown_1 += &shown(world, &attribute, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &world
                .look_up("persistence.sqlite._backend:_REPOSITORY_FACTORIES")
                .await?,
            &attribute,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("sqlite repository ");
                        shown_2 += &shown(world, &attribute, 'r', "").await?;
                        shown_2.push_str(" already registered");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let new_3 = factory.clone();
        put_item(
            world,
            &world
                .look_up("persistence.sqlite._backend:_REPOSITORY_FACTORIES")
                .await?,
            &attribute,
            new_3,
        )
        .await?;
        let mut each_4 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_8 = capabilities.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let name = part_6;
            let value = part_7;
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([
                            world
                                .look_up("persistence.sqlite._backend:_BASE_CAPABILITIES")
                                .await?,
                            name.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("unknown capability field ");
                            shown_9 += &shown(world, &name, 'r', "").await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let new_10 = value.clone();
            put_item(
                world,
                &world
                    .look_up("persistence.sqlite._backend:_CAPABILITY_OVERRIDES")
                    .await?,
                &name,
                new_10,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:_store_error`
fn store_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let message = call(world, "builtins:str", Args::new([exc.clone()])).await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._backend:is_disk_full_error",
                    Args::new([exc.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:DiskFull",
                Args::new([message.clone()]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._backend:is_sqlite_lock_error",
                    Args::new([exc.clone()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._backend:_is_no_more_rows",
                        Args::new([exc.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:StoreContention",
                Args::new([message.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &world.call(&message, "lower", Args::default()).await?,
            &world
                .look_up("persistence.sqlite._backend:_DISK_IO_ERROR_MARKER")
                .await?,
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:TransientStoreError",
                Args::new([message.clone()]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._backend:is_fts_scoped_corruption_error",
                    Args::new([exc.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:SearchIndexCorrupt",
                Args::new([message.clone()]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._backend:is_malformed_schema_error",
                    Args::new([exc.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:MalformedSchema",
                Args::new([message.clone()]),
            )
            .await;
        }
        if equal(
            world,
            &call(
                world,
                "persistence.sqlite._backend:classify_persistence_error",
                Args::new([exc.clone()]),
            )
            .await?,
            &text("corrupt"),
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:CorruptStoreError",
                Args::new([message.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &world.call(&message, "lower", Args::default()).await?,
            &text("unable to open database file"),
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite._backend:StoreUnavailable",
                Args::new([message.clone()]),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite._backend:PermanentStoreError",
            Args::new([message.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._backend:translated`
fn translated(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite._backend:DeletedWalGenerationError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._backend:DeletedWalGeneration",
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
            } else if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite._backend:StateDbReplacedError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._backend:StoreReplaced",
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
            } else if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite._backend:StateDbCorruptError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite._backend:StoreQuarantined",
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
            } else if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let error = call(
                        world,
                        "persistence.sqlite._backend:_store_error",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    if world
                        .is_instance(
                            &error,
                            &world
                                .look_up("persistence.sqlite._backend:DiskFull")
                                .await?,
                        )
                        .await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._backend:release_reserve",
                                    Args::default(),
                                )
                                .await?,
                            )
                            .await?
                    {
                        world
                            .call(
                                &world.look_up("persistence.sqlite._backend:logger").await?,
                                "warning",
                                Args::new([
                                    text("%s"),
                                    call(
                                        world,
                                        "persistence.sqlite._backend:reserve_release_notice",
                                        Args::default(),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?;
                    }
                    return Err(raised_from(world, &error, &exc).await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:_store_executor`
fn store_executor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("persistence.sqlite._backend:_executor_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if &world
                .look_up("persistence.sqlite._backend:_executor")
                .await?
                .is_none()
            {
                put_global(
                    world,
                    "persistence.sqlite._backend",
                    "_executor",
                    call(
                        world,
                        "persistence.sqlite._backend:ThreadPoolExecutor",
                        Args::default()
                            .with(
                                "max_workers",
                                world
                                    .look_up("persistence.sqlite._backend:_EXECUTOR_WORKERS")
                                    .await?,
                            )
                            .with("thread_name_prefix", text("hermes-sqlite-store")),
                    )
                    .await?,
                )
                .await?;
            }
            return Ok(Flow::Return(
                world
                    .look_up("persistence.sqlite._backend:_executor")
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

/// `persistence.sqlite._backend:_home_bound`
fn home_bound(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let push_state = world.look_up("hermes_scope:push_state").await?;
        let bind = {
            let first_1 = world
                .call(
                    &op(world, Op::Div, &home, &text("config.yaml")).await?,
                    "is_file",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !equal(
                        world,
                        &world
                            .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                            .await?,
                        &world
                            .call(
                                &hermes_home_key,
                                "__call__",
                                Args::new([world
                                    .call(&get_hermes_home, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        };
        let token = if world.is_true(&bind).await? {
            world
                .call(
                    &push_state,
                    "__call__",
                    Args::default().with(
                        "home",
                        call(world, "builtins:str", Args::new([home.clone()])).await?,
                    ),
                )
                .await?
        } else {
            Val::None
        };
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if !token.is_none() {
                world.call(&token, "reset", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_2?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.__init__`
fn sqlite_backend_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stores = locals.take("stores");
        let read_only = locals.take("read_only");
        let read_patience_s = locals.take("read_patience_s");
        let check_drift = locals.take("check_drift");
        let record_init_error = locals.take("record_init_error");
        world
            .set(&this, "_stores", {
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&stores, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let path = part_5;
                    new_1.put(
                        key.clone(),
                        call(
                            world,
                            "persistence.sqlite._backend:Path",
                            Args::new([path.clone()]),
                        )
                        .await?,
                    );
                }
                new_1.done()
            })
            .await?;
        world.set(&this, "read_only", read_only.clone()).await?;
        world
            .set(&this, "_read_patience_s", read_patience_s.clone())
            .await?;
        world
            .set(&this, "_check_drift", check_drift.clone())
            .await?;
        world
            .set(&this, "_record_init_error", record_init_error.clone())
            .await?;
        world
            .set(
                &this,
                "executor",
                call(
                    world,
                    "persistence.sqlite._backend:_store_executor",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_holders", NewDict::default().done())
            .await?;
        world.set(&this, "_retired", list(vec![])).await?;
        world.set(&this, "_lent", Val::Bool(false)).await?;
        world.set(&this, "_closed", Val::Bool(false)).await?;
        world
            .set(
                &this,
                "capabilities",
                call(
                    world,
                    "dataclasses:replace",
                    Args::new([world
                        .look_up("persistence.sqlite._backend:_BASE_CAPABILITIES")
                        .await?])
                    .all_named(
                        &world
                            .look_up("persistence.sqlite._backend:_CAPABILITY_OVERRIDES")
                            .await?,
                        world,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.lending`
fn sqlite_backend_lending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let key = locals.take("key");
        let holder = locals.take("holder");
        let backend = world
            .call(
                &cls,
                "__call__",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(
                        key.clone(),
                        call(
                            world,
                            "persistence.sqlite._backend:Path",
                            Args::new([world.get(&holder, "db_path").await?]),
                        )
                        .await?,
                    );
                    new_1.done()
                }]),
            )
            .await?;
        let new_2 = holder.clone();
        put_item(world, &world.get(&backend, "_holders").await?, &key, new_2).await?;
        world.set(&backend, "_lent", Val::Bool(true)).await?;
        Ok(backend.clone())
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.open`
fn sqlite_backend_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope = locals.take("scope");
        let path = world
            .call(
                &world.get(&this, "_stores").await?,
                "get",
                Args::new([world.get(&scope, "hermes_home_key").await?]),
            )
            .await?;
        if path.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("this SQLite backend holds no store for ");
                        shown_1 += &shown(world, &world.get(&scope, "profile_dir").await?, ' ', "")
                            .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&this, "_require_open", Args::default()).await?;
        call(
            world,
            "persistence.sqlite._backend:SQLiteStore",
            Args::new([this.clone(), scope.clone(), path.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._backend:SQLiteBackend._require_open`
fn sqlite_backend_require_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_closed").await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("SQLite backend used after close")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteBackend._usable`
fn sqlite_backend_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = locals.take("holder");
        Ok({
            let first_2 = Val::Bool(!holder.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world.get(&this, "read_only").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&holder, "_shared_registry_owned").await?
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `persistence.sqlite._backend:SQLiteBackend._holder`
fn sqlite_backend_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let reacquire = locals.take("reacquire");
        let held = locals.take("held");
        let path = item(world, &world.get(&this, "_stores").await?, &key).await?;
        let mut current = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_closed").await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("SQLite backend used after close")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&world.get(&this, "_lent").await?).await? {
                return Ok(Flow::Return(
                    item(world, &world.get(&this, "_holders").await?, &key).await?,
                ));
            }
            current = world
                .call(
                    &world.get(&this, "_holders").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !held.is_none()
                && ((is_same(&held, &current))
                    || (contains(world, &world.get(&this, "_retired").await?, &held).await?))
                && (world
                    .is_true(
                        &world
                            .call(&this, "_usable", Args::new([held.clone()]))
                            .await?,
                    )
                    .await?
                    || !world.is_true(&reacquire).await?)
            {
                return Ok(Flow::Return(held.clone()));
            }
            if !current.is_none()
                && (world.is_true(&world.get(&this, "read_only").await?).await?
                    || !world.is_true(&reacquire).await?)
            {
                return Ok(Flow::Return(current.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut fresh = Val::None;
        let scope_3 = call(
            world,
            "persistence.sqlite._backend:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let scope_5 = call(
                world,
                "persistence.sqlite._backend:_home_bound",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                fresh = if world.is_true(&world.get(&this, "read_only").await?).await? {
                    call(
                        world,
                        "persistence.sqlite._backend:StoreHolder",
                        Args::new([path.clone()])
                            .with("read_only", Val::Bool(true))
                            .with(
                                "read_patience_s",
                                world.get(&this, "_read_patience_s").await?,
                            )
                            .with("check_drift", world.get(&this, "_check_drift").await?)
                            .with(
                                "record_init_error",
                                world.get(&this, "_record_init_error").await?,
                            ),
                    )
                    .await?
                } else {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._backend:_registry")
                                .await?,
                            "acquire",
                            Args::new([path.clone()]),
                        )
                        .await?
                };
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        let mut closed = Val::None;
        let scope_7 = world.get(&this, "_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            current = world
                .call(
                    &world.get(&this, "_holders").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            closed = world.get(&this, "_closed").await?;
            if !world.is_true(&closed).await?
                && (!is_same(&fresh, &current))
                && !(world.is_true(&world.get(&this, "read_only").await?).await?
                    && !current.is_none())
            {
                if !current.is_none()
                    && world
                        .is_true(
                            &world
                                .call(&this, "_usable", Args::new([current.clone()]))
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &world.get(&this, "_retired").await?,
                            "append",
                            Args::new([current.clone()]),
                        )
                        .await?;
                } else if !current.is_none()
                    && world
                        .is_true(&world.get(&current, "_closed_by_close_all").await?)
                        .await?
                {
                    world.set(&fresh, "_reopen_notice", Val::Bool(true)).await?;
                }
                let new_9 = fresh.clone();
                put_item(world, &world.get(&this, "_holders").await?, &key, new_9).await?;
                return Ok(Flow::Return(fresh.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite._backend:_registry")
                    .await?,
                "release_or_close",
                Args::new([fresh.clone()]),
            )
            .await?;
        if world.is_true(&closed).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("SQLite backend used after close")]),
                )
                .await?,
            )
            .await);
        }
        Ok(current.clone())
    })
}

/// `persistence.sqlite._backend:SQLiteBackend._release_holders`
fn sqlite_backend_release_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut holders = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_lent").await?).await? {
                return Ok(Flow::Return(Val::None));
            }
            holders = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.get(&this, "_holders").await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                &world.get(&this, "_retired").await?,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "_holders").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world.set(&this, "_retired", list(vec![])).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut each_3 = Each::of(world, &holders).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let holder = thing_4;
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._backend:_registry")
                        .await?,
                    "release_or_close",
                    Args::new([holder.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteBackend._admin_file`
fn sqlite_backend_admin_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        if !(world
            .is_instance(
                &target,
                &world
                    .look_up("persistence.sqlite._backend:ProfileScope")
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "persistence.sqlite._backend:Path",
                Args::new([target.clone()]),
            )
            .await;
        }
        let path = world
            .call(
                &world.get(&this, "_stores").await?,
                "get",
                Args::new([world.get(&target, "hermes_home_key").await?]),
            )
            .await?;
        if path.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("this SQLite backend holds no store for ");
                        shown_1 +=
                            &shown(world, &world.get(&target, "profile_dir").await?, ' ', "")
                                .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(path.clone())
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.open_store_admin`
fn sqlite_backend_open_store_admin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        let read_only = locals.take("read_only");
        let sqlitestoreadmin = world
            .look_up("persistence.sqlite.admin:SQLiteStoreAdmin")
            .await?;
        world
            .call(
                &sqlitestoreadmin,
                "__call__",
                Args::new([world
                    .call(&this, "_admin_file", Args::new([target.clone()]))
                    .await?])
                .with("read_only", read_only.clone()),
            )
            .await
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.open_profile_repair`
fn sqlite_backend_open_profile_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope = locals.take("scope");
        let read_only = locals.take("read_only");
        let sqliteprofilerepairadmin = world
            .look_up("persistence.sqlite.admin:SQLiteProfileRepairAdmin")
            .await?;
        world
            .call(
                &sqliteprofilerepairadmin,
                "__call__",
                Args::new([world
                    .call(&this, "_admin_file", Args::new([scope.clone()]))
                    .await?])
                .with("read_only", read_only.clone()),
            )
            .await
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.reopen`
fn sqlite_backend_reopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_release_holders", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteBackend.close`
fn sqlite_backend_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_closed", Val::Bool(true)).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world
            .call(&this, "_release_holders", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteStore.__init__`
fn sqlite_store_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backend = locals.take("backend");
        let scope = locals.take("scope");
        let store_path = locals.take("store_path");
        world.set(&this, "scope", scope.clone()).await?;
        world.set(&this, "store_path", store_path.clone()).await?;
        world
            .set(&this, "read_only", world.get(&backend, "read_only").await?)
            .await?;
        world
            .set(
                &this,
                "read_patience_s",
                world.get(&backend, "_read_patience_s").await?,
            )
            .await?;
        world
            .set(
                &this,
                "capabilities",
                world.get(&backend, "capabilities").await?,
            )
            .await?;
        world
            .set(&this, "executor", world.get(&backend, "executor").await?)
            .await?;
        world.set(&this, "_backend", backend.clone()).await?;
        world.set(&this, "_held", Val::None).await?;
        world
            .set(
                &this,
                "aio",
                call(
                    world,
                    "persistence.sqlite._backend:AwaitableStore",
                    Args::new([this.clone()]),
                )
                .await?,
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._backend:CAPABILITY_ATTRIBUTES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attribute = thing_2;
            let factory = world
                .call(
                    &world
                        .look_up("persistence.sqlite._backend:_REPOSITORY_FACTORIES")
                        .await?,
                    "get",
                    Args::new([attribute.clone()]),
                )
                .await?;
            if !factory.is_none() {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        this.clone(),
                        attribute.clone(),
                        world
                            .call(&factory, "__call__", Args::new([this.clone()]))
                            .await?,
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteStore.holder`
fn sqlite_store_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reacquire = locals.take("reacquire");
        world
            .set(
                &this,
                "_held",
                world
                    .call(
                        &world.get(&this, "_backend").await?,
                        "_holder",
                        Args::new([world.get(&this, "scope.hermes_home_key").await?])
                            .with("reacquire", reacquire.clone())
                            .with("held", world.get(&this, "_held").await?),
                    )
                    .await?,
            )
            .await?;
        world.get(&this, "_held").await
    })
}

/// `persistence.sqlite._backend:SQLiteStore.ready`
fn sqlite_store_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "holder", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._backend:SQLiteStore.serves_same_store`
fn sqlite_store_serves_same_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(
                        &other,
                        &world
                            .look_up("persistence.sqlite._backend:SQLiteStore")
                            .await?,
                    )
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(is_same(
                    &world.call(&this, "holder", Args::default()).await?,
                    &world.call(&other, "holder", Args::default()).await?,
                ))
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite._backend:SQLiteStore.require_open`
fn sqlite_store_require_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_backend").await?,
                "_require_open",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._backend:register_repository",
        register_repository
    ),
    code!("persistence.sqlite._backend:_store_error", store_error),
    code!("persistence.sqlite._backend:translated", translated),
    code!(
        "persistence.sqlite._backend:_store_executor",
        store_executor
    ),
    code!("persistence.sqlite._backend:_home_bound", home_bound),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.__init__",
        sqlite_backend_init
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.lending",
        sqlite_backend_lending
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.open",
        sqlite_backend_open
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend._require_open",
        sqlite_backend_require_open
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend._usable",
        sqlite_backend_usable
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend._holder",
        sqlite_backend_holder
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend._release_holders",
        sqlite_backend_release_holders
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend._admin_file",
        sqlite_backend_admin_file
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.open_store_admin",
        sqlite_backend_open_store_admin
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.open_profile_repair",
        sqlite_backend_open_profile_repair
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.reopen",
        sqlite_backend_reopen
    ),
    code!(
        "persistence.sqlite._backend:SQLiteBackend.close",
        sqlite_backend_close
    ),
    code!(
        "persistence.sqlite._backend:SQLiteStore.__init__",
        sqlite_store_init
    ),
    code!(
        "persistence.sqlite._backend:SQLiteStore.holder",
        sqlite_store_holder
    ),
    code!(
        "persistence.sqlite._backend:SQLiteStore.ready",
        sqlite_store_ready
    ),
    code!(
        "persistence.sqlite._backend:SQLiteStore.serves_same_store",
        sqlite_store_serves_same_store
    ),
    code!(
        "persistence.sqlite._backend:SQLiteStore.require_open",
        sqlite_store_require_open
    ),
];
