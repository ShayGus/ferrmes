//! `persistence.sqlite._registry` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._registry:_TeardownBarrier.__init__`
fn teardown_barrier_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "event",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        world.set(&this, "pending", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:_Generation.__init__`
fn generation_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let db = locals.take("db");
        let identity = locals.take("identity");
        world.set(&this, "path", path.clone()).await?;
        world.set(&this, "db", db.clone()).await?;
        world.set(&this, "refcount", Val::Int(1)).await?;
        world.set(&this, "identity", identity.clone()).await?;
        world.set(&this, "retired", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:_open_holder`
fn open_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let storeholder = world
            .look_up("persistence.sqlite._holder:StoreHolder")
            .await?;
        world
            .call(
                &storeholder,
                "__call__",
                Args::default().with("db_path", path.clone()),
            )
            .await
    })
}

/// `persistence.sqlite._registry:_teardown`
fn teardown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .set(&db, "_shared_registry_owned", Val::Bool(false))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite._registry:_close_quietly",
            Args::new([db.clone(), text("Error closing shared StoreHolder")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:_close_quietly`
fn close_quietly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let debug_message = locals.take("debug_message");
        let mut done_1 = block(async {
            world.call(&db, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let retiredgenerationcaptureerror = world
                        .look_up("persistence.sqlite._state.dbfile:RetiredGenerationCaptureError")
                        .await?;
                    if world
                        .is_instance(&exc, &retiredgenerationcaptureerror)
                        .await?
                    {
                        world
                            .call(
                                &world.look_up("persistence.sqlite._registry:logger").await?,
                                "error",
                                Args::new([
                                    text("StoreHolder for %s did not settle at close: %s"),
                                    call(
                                        world,
                                        "persistence.sqlite._registry:_db_path_of",
                                        Args::new([db.clone()]),
                                    )
                                    .await?,
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &world.look_up("persistence.sqlite._registry:logger").await?,
                                "debug",
                                Args::new([debug_message.clone()])
                                    .with("exc_info", error_2.clone()),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:_path_lifecycle_lock_locked`
fn path_lifecycle_lock_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut lock = world
            .call(
                &world
                    .look_up("persistence.sqlite._registry:_path_lifecycle_locks")
                    .await?,
                "get",
                Args::new([path.clone()]),
            )
            .await?;
        if lock.is_none() {
            lock = call(world, "threading:Lock", Args::default()).await?;
            let new_1 = lock.clone();
            put_item(
                world,
                &world
                    .look_up("persistence.sqlite._registry:_path_lifecycle_locks")
                    .await?,
                &path,
                new_1,
            )
            .await?;
        }
        Ok(lock.clone())
    })
}

/// `persistence.sqlite._registry:_admit_teardown_locked`
fn admit_teardown_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut barrier = world
            .call(
                &world
                    .look_up("persistence.sqlite._registry:_tearing_down")
                    .await?,
                "get",
                Args::new([path.clone()]),
            )
            .await?;
        if barrier.is_none() {
            let value_1 = call(
                world,
                "persistence.sqlite._registry:_TeardownBarrier",
                Args::default(),
            )
            .await?;
            barrier = value_1.clone();
            let new_2 = value_1.clone();
            put_item(
                world,
                &world
                    .look_up("persistence.sqlite._registry:_tearing_down")
                    .await?,
                &path,
                new_2,
            )
            .await?;
        }
        let own_3 = barrier.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_3, "pending").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_3, "pending", new).await?;
        Ok(barrier.clone())
    })
}

/// `persistence.sqlite._registry:_finish_teardown`
fn finish_teardown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let barrier = locals.take("barrier");
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = barrier.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "pending").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "pending", new).await?;
            if ordered(
                world,
                &world.get(&barrier, "pending").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if is_same(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_tearing_down")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?,
                &barrier,
            ) {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_tearing_down")
                            .await?,
                        "pop",
                        Args::new([path.clone(), Val::None]),
                    )
                    .await?;
            }
            world
                .call(&world.get(&barrier, "event").await?, "set", Args::default())
                .await?;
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

/// `persistence.sqlite._registry:_teardown_generation`
fn teardown_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let db = locals.take("db");
        let barrier = locals.take("barrier");
        let mut lifecycle_lock = Val::None;
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            lifecycle_lock = call(
                world,
                "persistence.sqlite._registry:_path_lifecycle_lock_locked",
                Args::new([path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let done_3 = block(async {
            let scope_4 = lifecycle_lock.clone();
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                call(
                    world,
                    "persistence.sqlite._registry:_teardown",
                    Args::new([db.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_4, done_5).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if !barrier.is_none() {
                call(
                    world,
                    "persistence.sqlite._registry:_finish_teardown",
                    Args::new([path.clone(), barrier.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_3?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:_db_path_of`
fn db_path_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let path = call(
            world,
            "builtins:getattr",
            Args::new([db.clone(), text("db_path"), Val::None]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(if path.is_none() {
                Val::None
            } else {
                call(
                    world,
                    "persistence.sqlite._registry:Path",
                    Args::new([path.clone()]),
                )
                .await?
            }));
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

/// `persistence.sqlite._registry:_finish_opening`
fn finish_opening(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let opening = locals.take("opening");
        if is_same(
            &world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_opening")
                        .await?,
                    "get",
                    Args::new([path.clone()]),
                )
                .await?,
            &opening,
        ) {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_opening")
                        .await?,
                    "pop",
                    Args::new([path.clone(), Val::None]),
                )
                .await?;
        }
        world.call(&opening, "set", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:acquire`
fn acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let raw_path = call(
            world,
            "persistence.sqlite._registry:Path",
            Args::new([db_path.clone()]),
        )
        .await?;
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let refuse_planted_state_db_link = world
                .look_up("persistence.sqlite._state.dbfile:refuse_planted_state_db_link")
                .await?;
            world
                .call(
                    &refuse_planted_state_db_link,
                    "__call__",
                    Args::new([raw_path.clone()]),
                )
                .await?;
        }
        let mut path = Val::None;
        let mut done_1 = block(async {
            path = world.call(&raw_path, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    path = raw_path.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut generation = Val::None;
        let mut current = Val::None;
        let mut teardown = Val::None;
        let mut opening = Val::None;
        let mut lifecycle_lock = Val::None;
        let mut db = Val::None;
        let mut identity = Val::None;
        let mut existing = Val::None;
        let mut winner = Val::None;
        loop {
            let mut wait_for = Val::None;
            let scope_3 = world.look_up("persistence.sqlite._registry:_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                generation = world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_generations")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if !generation.is_none() {
                    current = call(
                        world,
                        "persistence.sqlite._registry:_stat_db_file_identity",
                        Args::new([path.clone()]),
                    )
                    .await?;
                    if !current.is_none()
                        && (!world.get(&generation, "identity").await?.is_none())
                        && (!equal(world, &current, &world.get(&generation, "identity").await?)
                            .await?)
                    {
                        world.set(&generation, "retired", Val::Bool(true)).await?;
                        remove_item(
                            world,
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            &path,
                        )
                        .await?;
                        let new_5 = generation.clone();
                        put_item(
                            world,
                            &world
                                .look_up("persistence.sqlite._registry:_retired")
                                .await?,
                            &call(
                                world,
                                "builtins:id",
                                Args::new([world.get(&generation, "db").await?]),
                            )
                            .await?,
                            new_5,
                        )
                        .await?;
                    } else {
                        let own_6 = generation.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_6, "refcount").await?,
                            &Val::Int(1),
                        )
                        .await?;
                        world.set(&own_6, "refcount", new).await?;
                        return Ok(Flow::Return(world.get(&generation, "db").await?));
                    }
                }
                teardown = world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_tearing_down")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if !teardown.is_none() {
                    wait_for = world.get(&teardown, "event").await?;
                } else {
                    opening = world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_opening")
                                .await?,
                            "get",
                            Args::new([path.clone()]),
                        )
                        .await?;
                    if opening.is_none() {
                        let value_7 = call(world, "threading:Event", Args::default()).await?;
                        opening = value_7.clone();
                        let new_8 = value_7.clone();
                        put_item(
                            world,
                            &world
                                .look_up("persistence.sqlite._registry:_opening")
                                .await?,
                            &path,
                            new_8,
                        )
                        .await?;
                        lifecycle_lock = call(
                            world,
                            "persistence.sqlite._registry:_path_lifecycle_lock_locked",
                            Args::new([path.clone()]),
                        )
                        .await?;
                    } else {
                        wait_for = opening.clone();
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if !wait_for.is_none() {
                world.call(&wait_for, "wait", Args::default()).await?;
                continue;
            }
            let mut done_9 = block(async {
                let scope_10 = lifecycle_lock.clone();
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    db = call(
                        world,
                        "persistence.sqlite._registry:_open_holder",
                        Args::new([path.clone()]),
                    )
                    .await?;
                    world
                        .set(&db, "_shared_registry_owned", Val::Bool(true))
                        .await?;
                    identity = call(
                        world,
                        "persistence.sqlite._registry:_stat_db_file_identity",
                        Args::new([path.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_10, done_11).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_9 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:BaseException")?).await? {
                    done_9 = block(async {
                        let scope_13 = world.look_up("persistence.sqlite._registry:_lock").await?;
                        enter(world, &scope_13).await?;
                        let done_14 = block(async {
                            call(
                                world,
                                "persistence.sqlite._registry:_finish_opening",
                                Args::new([path.clone(), opening.clone()]),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        leave(world, &scope_13, done_14).await?;
                        return Err(error_12.clone());
                    })
                    .await;
                }
            }
            done_9?;
            let scope_15 = world.look_up("persistence.sqlite._registry:_lock").await?;
            enter(world, &scope_15).await?;
            let done_16 = block(async {
                teardown = world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_tearing_down")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if teardown.is_none() {
                    existing = world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "get",
                            Args::new([path.clone()]),
                        )
                        .await?;
                    if !existing.is_none() {
                        let own_17 = existing.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_17, "refcount").await?,
                            &Val::Int(1),
                        )
                        .await?;
                        world.set(&own_17, "refcount", new).await?;
                        winner = world.get(&existing, "db").await?;
                    } else {
                        let new_18 = call(
                            world,
                            "persistence.sqlite._registry:_Generation",
                            Args::new([path.clone(), db.clone(), identity.clone()]),
                        )
                        .await?;
                        put_item(
                            world,
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            &path,
                            new_18,
                        )
                        .await?;
                        winner = db.clone();
                    }
                }
                call(
                    world,
                    "persistence.sqlite._registry:_finish_opening",
                    Args::new([path.clone(), opening.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_15, done_16).await?;
            if !teardown.is_none() {
                call(
                    world,
                    "persistence.sqlite._registry:_teardown_generation",
                    Args::new([path.clone(), db.clone()]),
                )
                .await?;
                world
                    .call(
                        &world.get(&teardown, "event").await?,
                        "wait",
                        Args::default(),
                    )
                    .await?;
                continue;
            }
            if !is_same(&winner, &db) {
                call(
                    world,
                    "persistence.sqlite._registry:_teardown_generation",
                    Args::new([path.clone(), db.clone()]),
                )
                .await?;
            }
            return Ok(winner.clone());
        }
    })
}

/// `persistence.sqlite._registry:release`
fn release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        if db.is_none() {
            return Ok(Val::Bool(false));
        }
        let key = call(world, "builtins:id", Args::new([db.clone()])).await?;
        let mut teardown_barrier = Val::None;
        let mut generation = Val::None;
        let mut needs_teardown = Val::None;
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            generation = world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_retired")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if generation.is_none() {
                let path = call(
                    world,
                    "persistence.sqlite._registry:_db_path_of",
                    Args::new([db.clone()]),
                )
                .await?;
                if path.is_none() {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                generation = world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_generations")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if generation.is_none() || (!is_same(&world.get(&generation, "db").await?, &db)) {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
            }
            let own_3 = generation.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "refcount").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "refcount", new).await?;
            needs_teardown = Val::Bool(
                ordered(
                    world,
                    &world.get(&generation, "refcount").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&needs_teardown).await? {
                if world
                    .is_true(&world.get(&generation, "retired").await?)
                    .await?
                {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_retired")
                                .await?,
                            "pop",
                            Args::new([key.clone(), Val::None]),
                        )
                        .await?;
                } else if is_same(
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "get",
                            Args::new([world.get(&generation, "path").await?]),
                        )
                        .await?,
                    &generation,
                ) {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "pop",
                            Args::new([world.get(&generation, "path").await?, Val::None]),
                        )
                        .await?;
                }
                teardown_barrier = call(
                    world,
                    "persistence.sqlite._registry:_admit_teardown_locked",
                    Args::new([world.get(&generation, "path").await?]),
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
        if world.is_true(&needs_teardown).await? {
            call(
                world,
                "persistence.sqlite._registry:_teardown_generation",
                Args::new([world.get(&generation, "path").await?, db.clone()])
                    .with("barrier", teardown_barrier.clone()),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._registry:_teardown_swept_generations`
fn teardown_swept_generations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generations = locals.take("generations");
        let teardown_barriers = locals.take("teardown_barriers");
        let active_teardowns = locals.take("active_teardowns");
        let by_path = NewDict::default().done();
        let mut generation = Val::None;
        let mut each_1 = Each::of(world, &generations).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            generation = thing_2;
            world
                .call(
                    &world
                        .call(
                            &by_path,
                            "setdefault",
                            Args::new([world.get(&generation, "path").await?, list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([generation.clone()]),
                )
                .await?;
        }
        let mut lifecycle_lock = Val::None;
        let mut each_3 = Each::of(
            world,
            &world.call(&by_path, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let path = part_5;
            let path_generations = part_6;
            let scope_7 = world.look_up("persistence.sqlite._registry:_lock").await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                lifecycle_lock = call(
                    world,
                    "persistence.sqlite._registry:_path_lifecycle_lock_locked",
                    Args::new([path.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_7, done_8).await?;
            let done_9 = block(async {
                let scope_10 = lifecycle_lock.clone();
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    let mut each_12 = Each::of(world, &path_generations).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        generation = thing_13;
                        call(
                            world,
                            "persistence.sqlite._registry:_teardown",
                            Args::new([world.get(&generation, "db").await?]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_10, done_11).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                call(
                    world,
                    "persistence.sqlite._registry:_finish_teardown",
                    Args::new([path.clone(), item(world, &teardown_barriers, &path).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await?;
            done_9?;
        }
        let mut each_15 = Each::of(world, &active_teardowns).await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let barrier = thing_16;
            world
                .call(
                    &world.get(&barrier, "event").await?,
                    "wait",
                    Args::default(),
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([generations.clone()])).await
    })
}

/// `persistence.sqlite._registry:close_all`
fn close_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let teardown_barriers = NewDict::default().done();
        let mut active_teardowns = Val::None;
        let mut generations = Val::None;
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            active_teardowns = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_tearing_down")
                            .await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            generations = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_retired")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            let mut each_3 = Each::of(
                world,
                &set(world, {
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &generations).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let generation_2 = thing_7;
                        all_5.push(world.get(&generation_2, "path").await?);
                    }
                    all_5
                })
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let path = thing_4;
                put_item(
                    world,
                    &teardown_barriers,
                    &path,
                    call(
                        world,
                        "persistence.sqlite._registry:_admit_teardown_locked",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_generations")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_retired")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            let mut each_8 = Each::of(world, &generations).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let generation = thing_9;
                world.set(&generation, "retired", Val::Bool(true)).await?;
                let new_10 = Val::Bool(true);
                world
                    .set(
                        &world.get(&generation, "db").await?,
                        "_closed_by_close_all",
                        new_10,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite._registry:_teardown_swept_generations",
            Args::new([
                generations.clone(),
                teardown_barriers.clone(),
                active_teardowns.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._registry:close_all_under`
fn close_all_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let mut root = Val::None;
        let mut done_1 = block(async {
            root = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite._registry:Path",
                                Args::new([directory.clone()]),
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    root = world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite._registry:Path",
                                Args::new([directory.clone()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let teardown_barriers = NewDict::default().done();
        let mut generations = Val::None;
        let mut active_teardowns = Val::None;
        let scope_3 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            generations = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:list",
                            Args::new([world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._registry:_generations")
                                        .await?,
                                    "values",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:list",
                            Args::new([world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._registry:_retired")
                                        .await?,
                                    "values",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let generation_2 = thing_7;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._registry:_path_is_under",
                                Args::new([world.get(&generation_2, "path").await?, root.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_5.push(generation_2.clone());
                }
                all_5
            });
            active_teardowns = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_tearing_down")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let path_2 = part_11;
                    let barrier = part_12;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._registry:_path_is_under",
                                Args::new([path_2.clone(), root.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_8.push(barrier.clone());
                }
                all_8
            });
            let selected_paths = set(world, {
                let mut all_13 = Vec::new();
                let mut each_14 = Each::of(world, &generations).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let generation_2 = thing_15;
                    all_13.push(world.get(&generation_2, "path").await?);
                }
                all_13
            })
            .await?;
            let mut each_16 = Each::of(world, &selected_paths).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let path = thing_17;
                put_item(
                    world,
                    &teardown_barriers,
                    &path,
                    call(
                        world,
                        "persistence.sqlite._registry:_admit_teardown_locked",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
            let mut each_18 = Each::of(world, &generations).await?;
            while let Some(thing_19) = each_18.next(world).await? {
                let generation = thing_19;
                world.set(&generation, "retired", Val::Bool(true)).await?;
                if is_same(
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "get",
                            Args::new([world.get(&generation, "path").await?]),
                        )
                        .await?,
                    &generation,
                ) {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "pop",
                            Args::new([world.get(&generation, "path").await?, Val::None]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._registry:_retired")
                            .await?,
                        "pop",
                        Args::new([
                            call(
                                world,
                                "builtins:id",
                                Args::new([world.get(&generation, "db").await?]),
                            )
                            .await?,
                            Val::None,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        let closed = call(
            world,
            "persistence.sqlite._registry:_teardown_swept_generations",
            Args::new([
                generations.clone(),
                teardown_barriers.clone(),
                active_teardowns.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._registry:_release_header_probes_under",
            Args::new([root.clone()]),
        )
        .await?;
        Ok(closed.clone())
    })
}

/// `persistence.sqlite._registry:_release_header_probes_under`
fn release_header_probes_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let liveconnectionerror = world
            .look_up("hermes_cli.sqlite_safe_read:LiveConnectionError")
            .await?;
        let offline_file_access = world
            .look_up("hermes_cli.sqlite_safe_read:offline_file_access")
            .await?;
        let close_header_probe_if_unchanged = world
            .look_up("persistence.sqlite._state.dbfile:close_header_probe_if_unchanged")
            .await?;
        let header_probes_under = world
            .look_up("persistence.sqlite._state.dbfile:header_probes_under")
            .await?;
        let inodes_with_other_descriptors = world
            .look_up("persistence.sqlite._state.dbfile:inodes_with_other_descriptors")
            .await?;
        let candidates = NewDict::default().done();
        let mut key = Val::None;
        let mut entry = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&header_probes_under, "__call__", Args::new([root.clone()]))
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            key = part_3;
            entry = part_4;
            let mut done_5 = block(async {
                put_item(
                    world,
                    &candidates,
                    &key,
                    Val::tuple([
                        world
                            .call(
                                &call(
                                    world,
                                    "persistence.sqlite._registry:Path",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        entry.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    done_5 = block(async {
                        put_item(
                            world,
                            &candidates,
                            &key,
                            Val::tuple([
                                call(
                                    world,
                                    "persistence.sqlite._registry:Path",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                                entry.clone(),
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_5?;
        }
        if !world.is_true(&candidates).await? {
            return Ok(Val::None);
        }
        let mut locks = Val::None;
        let scope_7 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            locks = {
                let new_9 = NewDict::default();
                let mut each_10 = Each::of(
                    world,
                    &world.call(&candidates, "values", Args::default()).await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let path_2 = part_12;
                    let _entry_2 = part_13;
                    new_9.put(
                        path_2.clone(),
                        call(
                            world,
                            "persistence.sqlite._registry:_path_lifecycle_lock_locked",
                            Args::new([path_2.clone()]),
                        )
                        .await?,
                    );
                }
                new_9.done()
            };
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        let scope_14 = call(world, "contextlib:ExitStack", Args::default()).await?;
        let entered_16 = enter(world, &scope_14).await?;
        let done_15 = block(async {
            let stack = entered_16;
            let mut path = Val::None;
            let mut each_17 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([locks.clone()]).with("key", world.name("builtins:str")?),
                )
                .await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                path = thing_18;
                world
                    .call(
                        &stack,
                        "enter_context",
                        Args::new([item(world, &locks, &path).await?]),
                    )
                    .await?;
            }
            let held_elsewhere = world
                .call(
                    &inodes_with_other_descriptors,
                    "__call__",
                    Args::new([set(world, {
                        let mut all_19 = Vec::new();
                        let mut each_20 = Each::of(
                            world,
                            &world.call(&candidates, "values", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_21) = each_20.next(world).await? {
                            let [part_22, part_23] = unpack(world, &thing_21).await?;
                            let _path_2 = part_22;
                            let entry_2 = part_23;
                            all_19.push(
                                item(
                                    world,
                                    &entry_2,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                            );
                        }
                        all_19
                    })
                    .await?]),
                )
                .await?;
            if held_elsewhere.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let mut held = Val::None;
            let mut each_24 = Each::of(
                world,
                &world.call(&candidates, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_25) = each_24.next(world).await? {
                let [part_26, part_27] = unpack(world, &thing_25).await?;
                key = part_26;
                let [part_28, part_29] = unpack(world, &part_27).await?;
                path = part_28;
                entry = part_29;
                if contains(
                    world,
                    &held_elsewhere,
                    &item(
                        world,
                        &entry,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?
                {
                    continue;
                }
                let mut done_30 = block(async {
                    let scope_31 = world
                        .call(
                            &offline_file_access,
                            "__call__",
                            Args::new([path.clone()])
                                .with("what", text("close the header probe of")),
                        )
                        .await?;
                    enter(world, &scope_31).await?;
                    let done_32 = block(async {
                        held = world
                            .call(
                                &inodes_with_other_descriptors,
                                "__call__",
                                Args::new([set(
                                    world,
                                    vec![
                                        item(
                                            world,
                                            &entry,
                                            &slice(world, Val::Int(1), Val::None, Val::None)
                                                .await?,
                                        )
                                        .await?,
                                    ],
                                )
                                .await?]),
                            )
                            .await?;
                        if held.is_none()
                            || (contains(
                                world,
                                &held,
                                &item(
                                    world,
                                    &entry,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                            )
                            .await?)
                        {
                            return Ok(Flow::Continue);
                        }
                        world
                            .call(
                                &close_header_probe_if_unchanged,
                                "__call__",
                                Args::new([key.clone(), entry.clone()]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_31, done_32).await? {
                        flow @ Flow::Continue => return Ok(flow),
                        Flow::Next | Flow::Return(_) | Flow::Break => {}
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_33) = &done_30 {
                    let error_33 = error_33.clone();
                    if takes(world, &error_33, &liveconnectionerror).await? {
                        done_30 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_30? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_14, done_15).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:other_generations_for_path`
fn other_generations_for_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let exclude = locals.take("exclude");
        let mut path = Val::None;
        let mut done_1 = block(async {
            path = world
                .call(
                    &call(
                        world,
                        "persistence.sqlite._registry:Path",
                        Args::new([db_path.clone()]),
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    path = call(
                        world,
                        "persistence.sqlite._registry:Path",
                        Args::new([db_path.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let scope_3 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let generation = thing_7;
                    if !((!is_same(&world.get(&generation, "db").await?, &exclude))
                        && (equal(world, &world.get(&generation, "path").await?, &path).await?)
                        && !(world
                            .is_true(&world.get(&generation, "retired").await?)
                            .await?))
                    {
                        continue;
                    }
                    all_5.push({
                        let mut shown_8 = String::new();
                        shown_8.push_str("in-process live StoreHolder generation (refcount ");
                        shown_8 +=
                            &shown(world, &world.get(&generation, "refcount").await?, ' ', "")
                                .await?;
                        shown_8.push_str(")");
                        Val::from(shown_8)
                    });
                }
                all_5
            })));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:wal_active`
fn wal_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        call(
            world,
            "persistence.sqlite._registry:wal_active_on",
            Args::new([
                db_path.clone(),
                call(
                    world,
                    "persistence.sqlite._registry:_stat_db_file_identity",
                    Args::new([db_path.clone()]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._registry:wal_active_on`
fn wal_active_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let identity = locals.take("identity");
        let application_id = locals.take("application_id");
        let mut path = Val::None;
        let mut done_1 = block(async {
            path = world
                .call(
                    &call(
                        world,
                        "persistence.sqlite._registry:Path",
                        Args::new([db_path.clone()]),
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    path = call(
                        world,
                        "persistence.sqlite._registry:Path",
                        Args::new([db_path.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let scope_3 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let generation = world
                .call(
                    &world
                        .look_up("persistence.sqlite._registry:_generations")
                        .await?,
                    "get",
                    Args::new([path.clone()]),
                )
                .await?;
            if generation.is_none()
                || world
                    .is_true(&world.get(&generation, "retired").await?)
                    .await?
                || !(world
                    .is_true(&world.get(&generation, "db._wal_active").await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if identity.is_none()
                || (!equal(world, &world.get(&generation, "identity").await?, &identity).await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if !application_id.is_none() {
                let holder_app_id = call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_5 = world.get(&generation, "db._db_file_application_id").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                if world.is_true(&holder_app_id).await?
                    && (!equal(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_6 = application_id.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                        &holder_app_id,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:live_shared_session_dbs`
fn live_shared_session_dbs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let g = thing_5;
                    if !(!(world.is_true(&world.get(&g, "retired").await?).await?)) {
                        continue;
                    }
                    all_3.push(world.get(&g, "db").await?);
                }
                all_3
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:borrow_live_shared_session_dbs`
fn borrow_live_shared_session_dbs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut borrowed = Val::None;
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let borrowed_generations = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._registry:_generations")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let generation_2 = thing_5;
                    if !(!(world
                        .is_true(&world.get(&generation_2, "retired").await?)
                        .await?))
                    {
                        continue;
                    }
                    all_3.push(generation_2.clone());
                }
                all_3
            });
            borrowed = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &borrowed_generations).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let generation_2 = thing_8;
                    all_6.push(world.get(&generation_2, "db").await?);
                }
                all_6
            });
            let mut each_9 = Each::of(world, &borrowed_generations).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let generation = thing_10;
                let own_11 = generation.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_11, "refcount").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_11, "refcount", new).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let done_12 = block(async {
            locals.give(borrowed.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            let mut each_14 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([borrowed.clone()])).await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let db = thing_15;
                call(
                    world,
                    "persistence.sqlite._registry:release",
                    Args::new([db.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_12?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:stats`
fn stats(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("persistence.sqlite._registry:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let new_3 = NewDict::default();
                new_3.put(
                    text("live_generations"),
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.sqlite._registry:_generations")
                            .await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("retired_generations"),
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.sqlite._registry:_retired")
                            .await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("total_refcounts"),
                    call(
                        world,
                        "builtins:sum",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &world
                                    .call(
                                        &world
                                            .look_up("persistence.sqlite._registry:_generations")
                                            .await?,
                                        "values",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let g = thing_6;
                                all_4.push(world.get(&g, "refcount").await?);
                            }
                            all_4
                        })]),
                    )
                    .await?,
                );
                new_3.done()
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._registry:release_or_close`
fn release_or_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._registry:release",
                    Args::new([db.clone()]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "persistence.sqlite._registry:_close_quietly",
                Args::new([db.clone(), text("release_or_close fallback close failed")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._registry:_TeardownBarrier.__init__",
        teardown_barrier_init
    ),
    code!(
        "persistence.sqlite._registry:_Generation.__init__",
        generation_init
    ),
    code!("persistence.sqlite._registry:_open_holder", open_holder),
    code!("persistence.sqlite._registry:_teardown", teardown),
    code!("persistence.sqlite._registry:_close_quietly", close_quietly),
    code!(
        "persistence.sqlite._registry:_path_lifecycle_lock_locked",
        path_lifecycle_lock_locked
    ),
    code!(
        "persistence.sqlite._registry:_admit_teardown_locked",
        admit_teardown_locked
    ),
    code!(
        "persistence.sqlite._registry:_finish_teardown",
        finish_teardown
    ),
    code!(
        "persistence.sqlite._registry:_teardown_generation",
        teardown_generation
    ),
    code!("persistence.sqlite._registry:_db_path_of", db_path_of),
    code!(
        "persistence.sqlite._registry:_finish_opening",
        finish_opening
    ),
    code!("persistence.sqlite._registry:acquire", acquire),
    code!("persistence.sqlite._registry:release", release),
    code!(
        "persistence.sqlite._registry:_teardown_swept_generations",
        teardown_swept_generations
    ),
    code!("persistence.sqlite._registry:close_all", close_all),
    code!(
        "persistence.sqlite._registry:close_all_under",
        close_all_under
    ),
    code!(
        "persistence.sqlite._registry:_release_header_probes_under",
        release_header_probes_under
    ),
    code!(
        "persistence.sqlite._registry:other_generations_for_path",
        other_generations_for_path
    ),
    code!("persistence.sqlite._registry:wal_active", wal_active),
    code!("persistence.sqlite._registry:wal_active_on", wal_active_on),
    code!(
        "persistence.sqlite._registry:live_shared_session_dbs",
        live_shared_session_dbs
    ),
    code!(
        "persistence.sqlite._registry:borrow_live_shared_session_dbs",
        borrow_live_shared_session_dbs
    ),
    code!("persistence.sqlite._registry:stats", stats),
    code!(
        "persistence.sqlite._registry:release_or_close",
        release_or_close
    ),
];
