//! `persistence.sqlite._state.readpool` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.readpool:slot_generation`
fn slot_generation(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_slot_cond")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .look_up("persistence.sqlite._state.readpool:_slot_generation")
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

/// `persistence.sqlite._state.readpool:notify_slot_returned`
fn notify_slot_returned(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_slot_cond")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "persistence.sqlite._state.readpool",
                "_slot_generation",
                change(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_slot_generation")
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.readpool:_slot_cond")
                        .await?,
                    "notify_all",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:wait_for_slot_since`
fn wait_for_slot_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seen_generation = locals.take("seen_generation");
        let timeout_s = locals.take("timeout_s");
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_slot_cond")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &world
                    .look_up("persistence.sqlite._state.readpool:_slot_generation")
                    .await?,
                &seen_generation,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            if ordered(world, &timeout_s, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.readpool:_slot_cond")
                        .await?,
                    "wait",
                    Args::default().with("timeout", timeout_s.clone()),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !equal(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_slot_generation")
                        .await?,
                    &seen_generation,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_proc_fd_targets`
fn proc_fd_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let fd_dir = {
            let mut shown_1 = String::new();
            shown_1.push_str("/proc/");
            shown_1 += &shown(world, &pid, ' ', "").await?;
            shown_1.push_str("/fd");
            Val::from(shown_1)
        };
        let mut each_2 = Each::of(
            world,
            &call(world, "os:listdir", Args::new([fd_dir.clone()])).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let fd = thing_3;
            let fd_path = {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &fd_dir, ' ', "").await?;
                shown_4.push_str("/");
                shown_4 += &shown(world, &fd, ' ', "").await?;
                Val::from(shown_4)
            };
            let mut done_5 = block(async {
                locals
                    .give(Val::tuple([
                        call(world, "os:readlink", Args::new([fd_path.clone()])).await?,
                        fd_path.clone(),
                    ]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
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
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_open_fd_count`
fn open_fd_count(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut exc = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text("/proc/self/fd"), text("/dev/fd")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let fd_dir = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:len",
                        Args::new([call(world, "os:listdir", Args::new([fd_dir.clone()])).await?]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        if contains(
                            world,
                            &Val::tuple([
                                world.look_up("errno:EMFILE").await?,
                                world.look_up("errno:ENFILE").await?,
                            ]),
                            &world.get(&exc, "errno").await?,
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::Int(-1)));
                        }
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

/// `persistence.sqlite._state.readpool:_fd_soft_limit`
fn fd_soft_limit(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .look_up("persistence.sqlite._state.readpool:_resource_unavailable")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut resource = Val::None;
        let mut done_1 = block(async {
            resource = world.look_up("resource").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    put_global(
                        world,
                        "persistence.sqlite._state.readpool",
                        "_resource_unavailable",
                        Val::Bool(true),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut soft = Val::None;
        let mut done_3 = block(async {
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &resource,
                        "getrlimit",
                        Args::new([world.get(&resource, "RLIMIT_NOFILE").await?]),
                    )
                    .await?,
            )
            .await?;
            soft = part_4;
            let _hard = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if contains(
            world,
            &Val::tuple([world.get(&resource, "RLIM_INFINITY").await?, Val::Int(-1)]),
            &soft,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(world, "builtins:int", Args::new([soft.clone()])).await
    })
}

/// `persistence.sqlite._state.readpool:_fd_headroom_ok`
fn fd_headroom_ok(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let need = locals.take("need");
        let fresh = locals.take("fresh");
        let soft = call(
            world,
            "persistence.sqlite._state.readpool:_fd_soft_limit",
            Args::default(),
        )
        .await?;
        if soft.is_none() {
            return Ok(Val::Bool(true));
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let mut cached = Val::None;
        let mut cache_valid = Val::None;
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_fd_usage_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .look_up("persistence.sqlite._state.readpool:_fd_usage_cache")
                    .await?,
            )
            .await?;
            let stamp = part_3;
            cached = part_4;
            cache_valid = Val::Bool(
                !world.is_true(&fresh).await?
                    && !cached.is_none()
                    && (ordered(
                        world,
                        &op(world, Op::Sub, &now, &stamp).await?,
                        &world
                            .look_up("persistence.sqlite._state.readpool:_FD_USAGE_CACHE_SECONDS")
                            .await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?),
            );
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !world.is_true(&cache_valid).await? {
            cached = call(
                world,
                "persistence.sqlite._state.readpool:_open_fd_count",
                Args::default(),
            )
            .await?;
            let scope_5 = world
                .look_up("persistence.sqlite._state.readpool:_fd_usage_lock")
                .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                put_global(
                    world,
                    "persistence.sqlite._state.readpool",
                    "_fd_usage_cache",
                    Val::tuple([now.clone(), cached.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
        }
        if cached.is_none() {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            (ordered(world, &cached, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &op(world, Op::Sub, &soft, &cached).await?,
                        &need,
                    )
                    .await?,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_FD_HEADROOM_RESERVE")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._state.readpool:_reclaim_idle_read_conn_anywhere`
fn reclaim_idle_read_conn_anywhere(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut budgets = Val::None;
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_read_budgets_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            budgets = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.readpool:_read_budgets")
                            .await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &budgets).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let budget = thing_6;
                if world
                    .is_true(&world.call(&budget, "reclaim_idle", Args::default()).await?)
                    .await?
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.__init__`
fn path_read_budget_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "permits",
                call(
                    world,
                    "threading:BoundedSemaphore",
                    Args::new([world
                        .look_up("persistence.sqlite._state.readpool:_READ_POOL_MAX")
                        .await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "search_permits",
                call(
                    world,
                    "threading:BoundedSemaphore",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(1),
                            op(
                                world,
                                Op::Floor,
                                &world
                                    .look_up("persistence.sqlite._state.readpool:_READ_POOL_MAX")
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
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
        world.set(&this, "path", text("")).await?;
        world.set(&this, "_in_use", Val::Int(0)).await?;
        world
            .set(&this, "_stats", {
                let new_1 = NewDict::default();
                new_1.put(text("reads"), Val::Int(0));
                new_1.put(text("peak_in_use"), Val::Int(0));
                new_1.put(text("waits"), Val::Int(0));
                new_1.put(text("wait_s_total"), Val::Float(0.0));
                new_1.put(text("wait_s_max"), Val::Float(0.0));
                new_1.put(text("waits_unserved"), Val::Int(0));
                new_1.put(text("writer_reads"), Val::Int(0));
                new_1.done()
            })
            .await?;
        world
            .set(
                &this,
                "_stats_logged_at",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_members",
                call(world, "weakref:WeakSet", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_duplicate_handles_warned", Val::Bool(false))
            .await?;
        world.set(&this, "_long_reads", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.notify_slot_returned`
fn path_read_budget_notify_slot_returned(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "persistence.sqlite._state.readpool:notify_slot_returned",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.register`
fn path_read_budget_register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db = locals.take("db");
        let mut handles = Val::None;
        let mut warn = Val::None;
        let mut creation_sites = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_members").await?,
                    "add",
                    Args::new([db.clone()]),
                )
                .await?;
            handles = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &world.get(&this, "_members").await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let member = thing_5;
                        if !(!(world
                            .is_true(&world.get(&member, "read_only").await?)
                            .await?)
                            && (!world.get(&member, "_conn").await?.is_none()))
                        {
                            continue;
                        }
                        all_3.push(Val::Int(1));
                    }
                    all_3
                })]),
            )
            .await?;
            warn = Val::Bool(
                (ordered(
                    world,
                    &handles,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_HANDLES_PER_PATH_WARN")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && !(world
                        .is_true(&world.get(&this, "_duplicate_handles_warned").await?)
                        .await?),
            );
            if world.is_true(&warn).await? {
                world
                    .set(&this, "_duplicate_handles_warned", Val::Bool(true))
                    .await?;
                creation_sites = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([list({
                                let mut all_6 = Vec::new();
                                let mut each_7 =
                                    Each::of(world, &world.get(&this, "_members").await?).await?;
                                while let Some(thing_8) = each_7.next(world).await? {
                                    let member = thing_8;
                                    if !(!(world
                                        .is_true(&world.get(&member, "read_only").await?)
                                        .await?))
                                    {
                                        continue;
                                    }
                                    all_6.push(world.get(&member, "_creation_site").await?);
                                }
                                all_6
                            })]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&warn).await? {
            world.call(&world.look_up("persistence.sqlite._state.readpool:logger").await?, "warning", Args::new([text("%d live SessionDB handles on %s in this process; each holds its own writer connection (read connections are capped at %d for the file). A long-lived process should share one handle per path. Created at: %s"), handles.clone(), world.get(&db, "db_path").await?, world.look_up("persistence.sqlite._state.readpool:_READ_POOL_MAX").await?, creation_sites.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.unregister`
fn path_read_budget_unregister(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db = locals.take("db");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_members").await?,
                    "discard",
                    Args::new([db.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.acquire`
fn path_read_budget_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let requester = locals.take("requester");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.readpool:_fd_headroom_ok",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            let scope_1 = world
                .look_up("persistence.sqlite._state.readpool:_read_budgets_lock")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                put_global(
                    world,
                    "persistence.sqlite._state.readpool",
                    "_read_open_denied_fd_headroom",
                    change(
                        world,
                        Op::Add,
                        &world
                            .look_up(
                                "persistence.sqlite._state.readpool:_read_open_denied_fd_headroom",
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_acquire_path_permit",
                        Args::new([requester.clone()]),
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
                    .call(&this, "_acquire_process_permit", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(
                &world.get(&this, "permits").await?,
                "release",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.release`
fn path_read_budget_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "permits").await?,
                "release",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.readpool:_process_read_permits")
                    .await?,
                "release",
                Args::default(),
            )
            .await?;
        world
            .call(&this, "notify_slot_returned", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget._acquire_process_permit`
fn path_read_budget_acquire_process_permit(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_2 = world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.readpool:_process_read_permits")
                        .await?,
                    "acquire",
                    Args::default().with("blocking", Val::Bool(false)),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(
                        world,
                        "persistence.sqlite._state.readpool:_reclaim_idle_read_conn_anywhere",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        world
                            .call(
                                &world
                                    .look_up(
                                        "persistence.sqlite._state.readpool:_process_read_permits",
                                    )
                                    .await?,
                                "acquire",
                                Args::default().with("blocking", Val::Bool(false)),
                            )
                            .await?
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget._acquire_path_permit`
fn path_read_budget_acquire_path_permit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let requester = locals.take("requester");
        Ok({
            let first_2 = world
                .call(
                    &world.get(&this, "permits").await?,
                    "acquire",
                    Args::default().with("blocking", Val::Bool(false)),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &this,
                            "reclaim_idle",
                            Args::default().with("exclude", requester.clone()),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        world
                            .call(
                                &world.get(&this, "permits").await?,
                                "acquire",
                                Args::default().with("blocking", Val::Bool(false)),
                            )
                            .await?
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.note_borrow`
fn path_read_budget_note_borrow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "_in_use").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_in_use", new).await?;
            let st = world.get(&this, "_stats").await?;
            let own_4 = st.clone();
            let index_5 = text("reads");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_4, &index_5).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_4, &index_5, new).await?;
            put_item(
                world,
                &st,
                &text("peak_in_use"),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        item(world, &st, &text("peak_in_use")).await?,
                        world.get(&this, "_in_use").await?,
                    ]),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world
            .call(&this, "_maybe_log_stats", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.note_return`
fn path_read_budget_note_return(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "_in_use").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_in_use", new).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.note_wait`
fn path_read_budget_note_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seconds = locals.take("seconds");
        let served = locals.take("served");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let st = world.get(&this, "_stats").await?;
            let own_3 = st.clone();
            let index_4 = text("waits");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            let own_5 = st.clone();
            let index_6 = text("wait_s_total");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_5, &index_6).await?,
                &seconds,
            )
            .await?;
            put_item(world, &own_5, &index_6, new).await?;
            put_item(
                world,
                &st,
                &text("wait_s_max"),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        item(world, &st, &text("wait_s_max")).await?,
                        seconds.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            if !world.is_true(&served).await? {
                let own_7 = st.clone();
                let index_8 = text("waits_unserved");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_7, &index_8).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_7, &index_8, new).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.note_writer_read`
fn path_read_budget_note_writer_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = world.get(&this, "_stats").await?;
            let index_4 = text("writer_reads");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world
            .call(&this, "_maybe_log_stats", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.stats`
fn path_read_budget_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let new_3 = NewDict::default();
                new_3.all(&world.get(&this, "_stats").await?, world).await?;
                new_3.put(text("in_use"), world.get(&this, "_in_use").await?);
                new_3.put(
                    text("cap"),
                    world
                        .look_up("persistence.sqlite._state.readpool:_READ_POOL_MAX")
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

/// `persistence.sqlite._state.readpool:_PathReadBudget._maybe_log_stats`
fn path_read_budget_maybe_log_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = call(world, "time:monotonic", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &world.get(&this, "_stats_logged_at").await?,
                )
                .await?,
                &world
                    .look_up("persistence.sqlite._state.readpool:_POOL_EXHAUSTION_WARN_INTERVAL_S")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            world.set(&this, "_stats_logged_at", now.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let st = world.call(&this, "stats", Args::default()).await?;
        world.call(&world.look_up("persistence.sqlite._state.readpool:logger").await?, "info", Args::new([text("read pool stats for %s: reads=%d peak_in_use=%d/%d waits=%d wait_total=%.3fs wait_max=%.3fs waits_unserved=%d writer_reads=%d"), world.get(&this, "path").await?, item(world, &st, &text("reads")).await?, item(world, &st, &text("peak_in_use")).await?, item(world, &st, &text("cap")).await?, item(world, &st, &text("waits")).await?, item(world, &st, &text("wait_s_total")).await?, item(world, &st, &text("wait_s_max")).await?, item(world, &st, &text("waits_unserved")).await?, item(world, &st, &text("writer_reads")).await?])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.admit_long_read`
fn path_read_budget_admit_long_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_long_read_admission_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.get(&this, "_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                if ordered(
                    world,
                    &world.get(&this, "_long_reads").await?,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_LONG_READS_PER_PATH")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            let need = op(
                world,
                Op::Mul,
                &world
                    .look_up("persistence.sqlite._state.readpool:_LONG_READ_FDS")
                    .await?,
                &op(
                    world,
                    Op::Add,
                    &Val::Int(1),
                    &world
                        .look_up("persistence.sqlite._state.readpool:_long_reads_opening")
                        .await?,
                )
                .await?,
            )
            .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._state.readpool:_fd_headroom_ok",
                        Args::default()
                            .with("need", need.clone())
                            .with("fresh", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?
                || (world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._state.readpool:_reclaim_idle_read_conn_anywhere",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._state.readpool:_fd_headroom_ok",
                                Args::default()
                                    .with("need", need.clone())
                                    .with("fresh", Val::Bool(true)),
                            )
                            .await?,
                        )
                        .await?))
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let scope_5 = world.get(&this, "_lock").await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                let own_7 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_7, "_long_reads").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_7, "_long_reads", new).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            put_global(
                world,
                "persistence.sqlite._state.readpool",
                "_long_reads_opening",
                change(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_long_reads_opening")
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.long_read_opened`
fn path_read_budget_long_read_opened(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_long_read_admission_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "persistence.sqlite._state.readpool",
                "_long_reads_opening",
                change(
                    world,
                    Op::Sub,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_long_reads_opening")
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.release_long_read`
fn path_read_budget_release_long_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "_long_reads").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_long_reads", new).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.long_reads`
fn path_read_budget_long_reads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(world.get(&this, "_long_reads").await?));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:_PathReadBudget.reclaim_idle`
fn path_read_budget_reclaim_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let exclude = locals.take("exclude");
        let mut members = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            members = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &world.get(&this, "_members").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let db = thing_5;
                    if !(!is_same(&db, &exclude)) {
                        continue;
                    }
                    all_3.push(db.clone());
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool({
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &members).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let member = thing_9;
                if world
                    .is_true(
                        &world
                            .call(&member, "_evict_one_idle_read_conn", Args::default())
                            .await?,
                    )
                    .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        }))
    })
}

/// `persistence.sqlite._state.readpool:_read_budget_key`
fn read_budget_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite._state.readpool:Path",
                                Args::new([db_path.clone()]),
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
                        call(world, "builtins:str", Args::new([db_path.clone()])).await?,
                    ));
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

/// `persistence.sqlite._state.readpool:_read_budget_for`
fn read_budget_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let key = call(
            world,
            "persistence.sqlite._state.readpool:_read_budget_key",
            Args::new([db_path.clone()]),
        )
        .await?;
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_read_budgets_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut budget = world
                .call(
                    &world
                        .look_up("persistence.sqlite._state.readpool:_read_budgets")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if budget.is_none() {
                budget = call(
                    world,
                    "persistence.sqlite._state.readpool:_PathReadBudget",
                    Args::default(),
                )
                .await?;
                world.set(&budget, "path", key.clone()).await?;
                let new_3 = budget.clone();
                put_item(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.readpool:_read_budgets")
                        .await?,
                    &key,
                    new_3,
                )
                .await?;
            }
            return Ok(Flow::Return(budget.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.readpool:read_pool_stats`
fn read_pool_stats(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut budgets = Val::None;
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_read_budgets_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            budgets = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.readpool:_read_budgets")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(world, &budgets).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let budget = part_7;
                new_3.put(
                    key.clone(),
                    world.call(&budget, "stats", Args::default()).await?,
                );
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite._state.readpool:note_read_pool_exhausted`
fn note_read_pool_exhausted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let key = call(world, "builtins:str", Args::new([db_path.clone()])).await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        let mut last = Val::None;
        let mut suppressed = Val::None;
        let scope_1 = world
            .look_up("persistence.sqlite._state.readpool:_pool_exhaustion_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
last = world.call(&world.look_up("persistence.sqlite._state.readpool:_pool_exhaustion_warned_at").await?, "get", Args::new([key.clone()])).await?;
if !last.is_none() && (ordered(world, &op(world, Op::Sub, &now, &last).await?, &world.look_up("persistence.sqlite._state.readpool:_POOL_EXHAUSTION_WARN_INTERVAL_S").await?, std::cmp::Ordering::is_lt).await?) {
let new_3 = op(world, Op::Add, &world.call(&world.look_up("persistence.sqlite._state.readpool:_pool_exhaustion_suppressed").await?, "get", Args::new([key.clone(), Val::Int(0)])).await?, &Val::Int(1)).await?;
put_item(world, &world.look_up("persistence.sqlite._state.readpool:_pool_exhaustion_suppressed").await?, &key, new_3).await?;
return Ok(Flow::Return(Val::None));
}
let new_4 = now.clone();
put_item(world, &world.look_up("persistence.sqlite._state.readpool:_pool_exhaustion_warned_at").await?, &key, new_4).await?;
suppressed = world.call(&world.look_up("persistence.sqlite._state.readpool:_pool_exhaustion_suppressed").await?, "pop", Args::new([key.clone(), Val::Int(0)])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("persistence.sqlite._state.readpool:logger").await?, "warning", Args::new([text("read pool at capacity (%d) for %s; serving this read from the locked writer connection, so it waits behind every in-flight write%s. Sustained, this means long writes or slow storage (a network filesystem) are holding readers too. Logged at most once per %.0fs per database."), world.look_up("persistence.sqlite._state.readpool:_READ_POOL_MAX").await?, db_path.clone(), if !last.is_none() { { let mut shown_5 = String::new();
shown_5.push_str(" (");
shown_5 += &shown(world, &suppressed, ' ', "").await?;
shown_5.push_str(" more reads since the last warning)");
Val::from(shown_5) } } else { text("") }, world.look_up("persistence.sqlite._state.readpool:_POOL_EXHAUSTION_WARN_INTERVAL_S").await?])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.readpool:slot_generation",
        slot_generation
    ),
    code!(
        "persistence.sqlite._state.readpool:notify_slot_returned",
        notify_slot_returned
    ),
    code!(
        "persistence.sqlite._state.readpool:wait_for_slot_since",
        wait_for_slot_since
    ),
    code!(
        "persistence.sqlite._state.readpool:_proc_fd_targets",
        proc_fd_targets
    ),
    code!(
        "persistence.sqlite._state.readpool:_open_fd_count",
        open_fd_count
    ),
    code!(
        "persistence.sqlite._state.readpool:_fd_soft_limit",
        fd_soft_limit
    ),
    code!(
        "persistence.sqlite._state.readpool:_fd_headroom_ok",
        fd_headroom_ok
    ),
    code!(
        "persistence.sqlite._state.readpool:_reclaim_idle_read_conn_anywhere",
        reclaim_idle_read_conn_anywhere
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.__init__",
        path_read_budget_init
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.notify_slot_returned",
        path_read_budget_notify_slot_returned
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.register",
        path_read_budget_register
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.unregister",
        path_read_budget_unregister
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.acquire",
        path_read_budget_acquire
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.release",
        path_read_budget_release
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget._acquire_process_permit",
        path_read_budget_acquire_process_permit
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget._acquire_path_permit",
        path_read_budget_acquire_path_permit
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.note_borrow",
        path_read_budget_note_borrow
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.note_return",
        path_read_budget_note_return
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.note_wait",
        path_read_budget_note_wait
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.note_writer_read",
        path_read_budget_note_writer_read
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.stats",
        path_read_budget_stats
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget._maybe_log_stats",
        path_read_budget_maybe_log_stats
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.admit_long_read",
        path_read_budget_admit_long_read
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.long_read_opened",
        path_read_budget_long_read_opened
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.release_long_read",
        path_read_budget_release_long_read
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.long_reads",
        path_read_budget_long_reads
    ),
    code!(
        "persistence.sqlite._state.readpool:_PathReadBudget.reclaim_idle",
        path_read_budget_reclaim_idle
    ),
    code!(
        "persistence.sqlite._state.readpool:_read_budget_key",
        read_budget_key
    ),
    code!(
        "persistence.sqlite._state.readpool:_read_budget_for",
        read_budget_for
    ),
    code!(
        "persistence.sqlite._state.readpool:read_pool_stats",
        read_pool_stats
    ),
    code!(
        "persistence.sqlite._state.readpool:note_read_pool_exhausted",
        note_read_pool_exhausted
    ),
];
