//! `hermes_cli.prune_advisor` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.prune_advisor:DiskSnapshot.low`
fn disk_snapshot_low(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "total_bytes").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let free_pct = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Mul,
                &world.get(&this, "free_bytes").await?,
                &Val::Float(100.0),
            )
            .await?,
            &world.get(&this, "total_bytes").await?,
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &world.get(&this, "free_bytes").await?,
                    &world
                        .look_up("hermes_cli.prune_advisor:LOW_FREE_FLOOR")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (ordered(
                        world,
                        &free_pct,
                        &world
                            .look_up("hermes_cli.prune_advisor:LOW_FREE_PERCENT")
                            .await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &world.get(&this, "free_bytes").await?,
                            &world
                                .look_up("hermes_cli.prune_advisor:LOW_FREE_HEADROOM")
                                .await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?),
                )
            }
        })
    })
}

/// `hermes_cli.prune_advisor:Advice.helps`
fn advice_helps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "prunable_sessions").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let lifted = call(
            world,
            "hermes_cli.prune_advisor:DiskSnapshot",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &world.get(&this, "disk.db_bytes").await?,
                    &world.get(&this, "reclaim_bytes").await?,
                )
                .await?,
                op(
                    world,
                    Op::Add,
                    &world.get(&this, "disk.free_bytes").await?,
                    &world.get(&this, "reclaim_bytes").await?,
                )
                .await?,
                world.get(&this, "disk.total_bytes").await?,
            ]),
        )
        .await?;
        Ok(Val::Bool(
            (ordered(
                world,
                &world.get(&this, "reclaim_bytes").await?,
                &world.look_up("hermes_cli.prune_advisor:GIB").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
                || !(world.is_true(&world.get(&lifted, "low").await?).await?),
        ))
    })
}

/// `hermes_cli.prune_advisor:_home`
fn home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if !home.is_none() {
            return call(
                world,
                "hermes_cli.prune_advisor:Path",
                Args::new([home.clone()]),
            )
            .await;
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        world
            .call(&get_hermes_home, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.prune_advisor:disk_snapshot`
fn disk_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let db = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.prune_advisor:_home",
                Args::new([home.clone()]),
            )
            .await?,
            &text("state.db"),
        )
        .await?;
        let mut size = Val::None;
        let mut usage = Val::None;
        let mut done_1 = block(async {
            size = world
                .get(
                    &call(world, "os:stat", Args::new([db.clone()])).await?,
                    "st_size",
                )
                .await?;
            usage = call(
                world,
                "shutil:disk_usage",
                Args::new([world.get(&db, "parent").await?]),
            )
            .await?;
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.prune_advisor:DiskSnapshot",
            Args::new([
                size.clone(),
                world.get(&usage, "free").await?,
                world.get(&usage, "total").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.prune_advisor:_effective_sessions`
fn effective_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let mut sessions = Val::None;
        let mut done_1 = block(async {
            sessions = world
                .call(
                    &world
                        .call(
                            &load_user_config_effective,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "hermes_cli.prune_advisor:_home",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                                &text("config.yaml"),
                            )
                            .await?])
                            .with("fail_closed", Val::Bool(true)),
                        )
                        .await?,
                    "get",
                    Args::new([text("sessions")]),
                )
                .await?;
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
                            &world.look_up("hermes_cli.prune_advisor:logger").await?,
                            "debug",
                            Args::new([
                                text("auto-prune advice: config unreadable: %s"),
                                exc.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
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
        Ok(
            if world
                .is_instance(&sessions, &world.name("builtins:dict")?)
                .await?
            {
                sessions.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.prune_advisor:_retention_days`
fn retention_days(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let mut days = Val::None;
        let mut done_1 = block(async {
            days = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(
                        &sessions,
                        "get",
                        Args::new([text("retention_days"), Val::Int(90)]),
                    )
                    .await?]),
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
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(90)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &days, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                days.clone()
            } else {
                Val::Int(90)
            },
        )
    })
}

/// `hermes_cli.prune_advisor:undecided`
fn undecided(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let sessions = call(
            world,
            "hermes_cli.prune_advisor:_effective_sessions",
            Args::new([home.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            !sessions.is_none() && (!contains(world, &sessions, &text("auto_prune")).await?),
        ))
    })
}

/// `hermes_cli.prune_advisor:_snooze_path`
fn snooze_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.prune_advisor:_home",
                Args::new([home.clone()]),
            )
            .await?,
            &world
                .look_up("hermes_cli.prune_advisor:_SNOOZE_FILE")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.prune_advisor:snoozed`
fn snoozed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let now = locals.take("now");
        let mut until = Val::None;
        let mut done_1 = block(async {
            until = call(
                world,
                "builtins:float",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "json:loads",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.prune_advisor:_snooze_path",
                                        Args::new([home.clone()]),
                                    )
                                    .await?,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?,
                        "get",
                        Args::new([text("snoozed_until"), Val::Int(0)]),
                    )
                    .await?]),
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
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:AttributeError")?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            ordered(
                world,
                &{
                    let first_3 = now.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(world, "time:time", Args::default()).await?
                    }
                },
                &until,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.prune_advisor:snooze`
fn snooze(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let seconds = locals.take("seconds");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        world
            .call(
                &atomic_json_write,
                "__call__",
                Args::new([
                    call(
                        world,
                        "hermes_cli.prune_advisor:_snooze_path",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    {
                        let new_1 = NewDict::default();
                        new_1.put(
                            text("snoozed_until"),
                            op(
                                world,
                                Op::Add,
                                &call(world, "time:time", Args::default()).await?,
                                &seconds,
                            )
                            .await?,
                        );
                        new_1.done()
                    },
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.prune_advisor:should_ask`
fn should_ask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let snap = call(
            world,
            "hermes_cli.prune_advisor:disk_snapshot",
            Args::new([home.clone()]),
        )
        .await?;
        if snap.is_none() || !(world.is_true(&world.get(&snap, "low").await?).await?) {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.prune_advisor:undecided",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.prune_advisor:snoozed",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        Ok(snap.clone())
    })
}

/// `hermes_cli.prune_advisor:advise`
fn advise(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let snap = call(
            world,
            "hermes_cli.prune_advisor:should_ask",
            Args::new([home.clone()]),
        )
        .await?;
        if snap.is_none() {
            return Ok(Val::None);
        }
        let sessions = {
            let first_1 = call(
                world,
                "hermes_cli.prune_advisor:_effective_sessions",
                Args::new([home.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let retention = call(
            world,
            "hermes_cli.prune_advisor:_retention_days",
            Args::new([sessions.clone()]),
        )
        .await?;
        let value_2 = Val::Int(0);
        let mut prunable = value_2.clone();
        let mut total = value_2.clone();
        let mut prunable_bytes = value_2.clone();
        let mut total_bytes = value_2.clone();
        let mut estimate_ok = Val::Bool(true);
        let mut done_3 = block(async {
            let open_persistence_reader = world
                .look_up("persistence_assembly:open_persistence_reader")
                .await?;
            let cached_total = call(
                world,
                "hermes_cli.prune_advisor:_cached_total_bytes",
                Args::new([home.clone(), world.get(&snap, "db_bytes").await?]),
            )
            .await?;
            let mut estimate = Val::None;
            let scope_4 = world
                .call(
                    &open_persistence_reader,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.prune_advisor:_home",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let store = entered_6;
                estimate = world
                    .call(
                        &world.get(&store, "maintenance").await?,
                        "prune_reclaim_estimate",
                        Args::new([retention.clone()])
                            .with("whole_lineages", Val::Bool(true))
                            .with("measure_total_bytes", Val::Bool(cached_total.is_none())),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([
                    world.get(&estimate, "prunable").await?,
                    world.get(&estimate, "total").await?,
                ]),
            )
            .await?;
            prunable = part_7;
            total = part_8;
            if world.is_true(&prunable).await? {
                prunable_bytes = world.get(&estimate, "prunable_bytes").await?;
                total_bytes = cached_total.clone();
                if total_bytes.is_none() {
                    total_bytes = world.get(&estimate, "total_bytes").await?;
                    call(
                        world,
                        "hermes_cli.prune_advisor:_store_estimate",
                        Args::new([home.clone()])
                            .with("total_bytes", total_bytes.clone())
                            .with("total_at_db_bytes", world.get(&snap, "db_bytes").await?),
                    )
                    .await?;
                }
                total_bytes = call(
                    world,
                    "builtins:max",
                    Args::new([total_bytes.clone(), prunable_bytes.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple({
                    let mut all_10 = Vec::new();
                    all_10.extend(
                        world
                            .items(
                                &world
                                    .look_up("hermes_cli.prune_advisor:STORE_FAILURES")
                                    .await?,
                            )
                            .await?,
                    );
                    all_10.push(world.name("builtins:OSError")?);
                    all_10.push(world.name("builtins:RuntimeError")?);
                    all_10.push(world.name("builtins:ValueError")?);
                    all_10
                }),
            )
            .await?
            {
                let exc = Val::from(error_9.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.prune_advisor:logger").await?,
                            "debug",
                            Args::new([
                                text("auto-prune advice: reclaim estimate unavailable: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    estimate_ok = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let reclaim = if world.is_true(&total_bytes).await? {
            call(
                world,
                "builtins:int",
                Args::new([op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Mul,
                        &world.get(&snap, "db_bytes").await?,
                        &prunable_bytes,
                    )
                    .await?,
                    &total_bytes,
                )
                .await?]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        let advice = call(
            world,
            "hermes_cli.prune_advisor:Advice",
            Args::new([
                snap.clone(),
                retention.clone(),
                call(world, "builtins:int", Args::new([prunable.clone()])).await?,
                call(world, "builtins:int", Args::new([total.clone()])).await?,
                reclaim.clone(),
                estimate_ok.clone(),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &sessions,
                            "get",
                            Args::new([text("vacuum_after_prune"), Val::Bool(true)]),
                        )
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        if world.is_true(&estimate_ok).await? {
            call(
                world,
                "hermes_cli.prune_advisor:_store_estimate",
                Args::new([home.clone()]).with("advice", {
                    let new_11 = NewDict::default();
                    new_11.put(text("retention_days"), retention.clone());
                    new_11.put(
                        text("prunable"),
                        world.get(&advice, "prunable_sessions").await?,
                    );
                    new_11.put(text("total"), world.get(&advice, "total_sessions").await?);
                    new_11.put(text("db_bytes"), world.get(&snap, "db_bytes").await?);
                    new_11.put(text("reclaim_bytes"), reclaim.clone());
                    new_11.done()
                }),
            )
            .await?;
        }
        Ok(advice.clone())
    })
}

/// `hermes_cli.prune_advisor:_read_estimate`
fn read_estimate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let read_json_or_empty = world.look_up("utils:read_json_or_empty").await?;
        world
            .call(
                &read_json_or_empty,
                "__call__",
                Args::new([op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_home",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.prune_advisor:_ESTIMATE_FILE")
                        .await?,
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.prune_advisor:_store_estimate`
fn store_estimate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let fields = locals.take("fields");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let data = call(
            world,
            "hermes_cli.prune_advisor:_read_estimate",
            Args::new([home.clone()]),
        )
        .await?;
        let now = call(world, "time:time", Args::default()).await?;
        let mut each_1 =
            Each::of(world, &world.call(&fields, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            put_item(world, &data, &key, value.clone()).await?;
            let new_5 = now.clone();
            put_item(
                world,
                &data,
                &{
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &key, ' ', "").await?;
                    shown_6.push_str("_at");
                    Val::from(shown_6)
                },
                new_5,
            )
            .await?;
        }
        let mut done_7 = block(async {
            world
                .call(
                    &atomic_json_write,
                    "__call__",
                    Args::new([
                        op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.prune_advisor:_home",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            &world
                                .look_up("hermes_cli.prune_advisor:_ESTIMATE_FILE")
                                .await?,
                        )
                        .await?,
                        data.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_8.clone());
                done_7 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.prune_advisor:logger").await?,
                            "debug",
                            Args::new([
                                text("auto-prune advice: estimate not cached: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.prune_advisor:_cached_total_bytes`
fn cached_total_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let db_bytes = locals.take("db_bytes");
        let data = call(
            world,
            "hermes_cli.prune_advisor:_read_estimate",
            Args::new([home.clone()]),
        )
        .await?;
        let mut total = Val::None;
        let mut at = Val::None;
        let mut base = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &data, &text("total_bytes")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &data, &text("total_bytes_at")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &data, &text("total_at_db_bytes")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            total = part_2;
            at = part_3;
            base = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:KeyError")?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if (ordered(
            world,
            &op(
                world,
                Op::Sub,
                &call(world, "time:time", Args::default()).await?,
                &at,
            )
            .await?,
            &world
                .look_up("hermes_cli.prune_advisor:TOTAL_BYTES_TTL")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || (ordered(world, &base, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (ordered(world, &total, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:int",
            Args::new([op(
                world,
                Op::Div,
                &op(world, Op::Mul, &total, &db_bytes).await?,
                &base,
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.prune_advisor:_gb`
fn gb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        Ok(
            if ordered(
                world,
                &n,
                &world.look_up("hermes_cli.prune_advisor:GIB").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &n,
                            &world.look_up("hermes_cli.prune_advisor:GIB").await?,
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_1.push_str(" GB");
                    Val::from(shown_1)
                }
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &call(world, "builtins:max", Args::new([n.clone(), Val::Int(0)]))
                                .await?,
                            &op(world, Op::Pow, &Val::Int(1024), &Val::Int(2)).await?,
                        )
                        .await?,
                        ' ',
                        ".0f",
                    )
                    .await?;
                    shown_2.push_str(" MB");
                    Val::from(shown_2)
                }
            },
        )
    })
}

/// `hermes_cli.prune_advisor:_sessions`
fn sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        op(
            world,
            Op::Add,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &n, ' ', "").await?;
                shown_1.push_str(" session");
                Val::from(shown_1)
            },
            &if equal(world, &n, &Val::Int(1)).await? {
                text("")
            } else {
                text("s")
            },
        )
        .await
    })
}

/// `hermes_cli.prune_advisor:advice_lines`
fn advice_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let advice = locals.take("advice");
        let command_prefix = locals.take("command_prefix");
        let d = world.get(&advice, "disk").await?;
        let lines = list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("Low disk space: ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&d, "free_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" free of ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&d, "total_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(". Your session history (state.db) uses ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&d, "db_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("Auto-prune is off. Turning it on deletes ended sessions inactive for more than ");
                shown_2 +=
                    &shown(world, &world.get(&advice, "retention_days").await?, ' ', "").await?;
                shown_2.push_str(" days, once a day (pinned and open sessions are kept).");
                Val::from(shown_2)
            },
        ]);
        if !(world
            .is_true(&world.get(&advice, "estimate_ok").await?)
            .await?)
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([text(
                        "Could not read state.db to estimate how much pruning would free.",
                    )]),
                )
                .await?;
        } else if equal(
            world,
            &world.get(&advice, "prunable_sessions").await?,
            &Val::Int(0),
        )
        .await?
        {
            let held = if world
                .is_true(&world.get(&advice, "total_sessions").await?)
                .await?
            {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("none of your ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.prune_advisor:_sessions",
                            Args::new([world.get(&advice, "total_sessions").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" is older than ");
                    shown_3 += &shown(world, &world.get(&advice, "retention_days").await?, ' ', "")
                        .await?;
                    shown_3.push_str(" days");
                    Val::from(shown_3)
                }
            } else {
                text("there is no session history to delete")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("Pruning will not help right now: ");
                        shown_4 += &shown(world, &held, ' ', "").await?;
                        shown_4.push_str(". Something else is filling this disk.");
                        Val::from(shown_4)
                    }]),
                )
                .await?;
        } else if !(world.is_true(&world.get(&advice, "helps").await?).await?) {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Pruning would remove only about ");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.prune_advisor:_gb",
                                Args::new([world.get(&advice, "reclaim_bytes").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(" of history (");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.prune_advisor:_sessions",
                                Args::new([world.get(&advice, "prunable_sessions").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("), which will not fix this disk on its own.");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        } else {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("Pruning would remove about ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.prune_advisor:_gb",
                                Args::new([world.get(&advice, "reclaim_bytes").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" of history (");
                        shown_6 += &shown(
                            world,
                            &world.get(&advice, "prunable_sessions").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" of ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.prune_advisor:_sessions",
                                Args::new([world.get(&advice, "total_sessions").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(").");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&advice, "estimate_ok").await?)
            .await?
            && world
                .is_true(&world.get(&advice, "prunable_sessions").await?)
                .await?
        {
            world.call(&lines, "append", Args::new([text("Deleted history frees space inside state.db; to give it back to the disk, run `hermes sessions optimize` with other Hermes windows closed.")])).await?;
        }
        let p = command_prefix.clone();
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &p, ' ', "").await?;
                    shown_7.push_str("autoprune on to enable, ");
                    shown_7 += &shown(world, &p, ' ', "").await?;
                    shown_7.push_str("autoprune off to keep everything (never asked again), ");
                    shown_7 += &shown(world, &p, ' ', "").await?;
                    shown_7.push_str("autoprune later to be reminded in a week.");
                    Val::from(shown_7)
                }]),
            )
            .await?;
        Ok(lines.clone())
    })
}

/// `hermes_cli.prune_advisor:notice_payload`
fn notice_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let advice = locals.take("advice");
        let d = world.get(&advice, "disk").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("text"), {
                let mut shown_2 = String::new();
                shown_2.push_str("⚠ Low disk (");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&d, "free_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" free) · /autoprune on|off|later");
                Val::from(shown_2)
            });
            new_1.put(
                text("detail"),
                world
                    .call(
                        &text("\n"),
                        "join",
                        Args::new([call(
                            world,
                            "hermes_cli.prune_advisor:advice_lines",
                            Args::new([advice.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
            );
            new_1.put(text("level"), text("warn"));
            new_1.put(text("kind"), text("sticky"));
            new_1.put(text("ttl_ms"), Val::None);
            new_1.put(
                text("key"),
                world.look_up("hermes_cli.prune_advisor:NOTICE_KEY").await?,
            );
            new_1.put(
                text("id"),
                world.look_up("hermes_cli.prune_advisor:NOTICE_KEY").await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.prune_advisor:answered`
fn answered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.prune_advisor:undecided",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.prune_advisor:snoozed",
                    Args::new([home.clone()]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.prune_advisor:notice_due`
fn notice_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let shown_ = locals.take("shown");
        if call(
            world,
            "hermes_cli.prune_advisor:should_ask",
            Args::new([home.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let last = world
            .call(
                &shown_,
                "get",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "hermes_cli.prune_advisor:_home",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::Bool(
            last.is_none()
                || (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:time", Args::default()).await?,
                        &last,
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.prune_advisor:SNOOZE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.prune_advisor:managed`
fn managed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let managed_scope = world.look_up("hermes_cli.managed_scope").await?;
        world
            .call(
                &managed_scope,
                "is_key_managed",
                Args::new([text("sessions.auto_prune")]),
            )
            .await
    })
}

/// `hermes_cli.prune_advisor:decide`
fn decide(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enable = locals.take("enable");
        let home = locals.take("home");
        let yaml = world.look_up("hermes_yaml").await?;
        let configwriteerror = world
            .look_up("hermes_cli.config_backend:ConfigWriteError")
            .await?;
        let write_config_key = world
            .look_up("hermes_cli.config_backend:write_config_key")
            .await?;
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        if world
            .is_true(&call(world, "hermes_cli.prune_advisor:managed", Args::default()).await?)
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let path = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.prune_advisor:_home",
                Args::new([home.clone()]),
            )
            .await?,
            &text("config.yaml"),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([world.get(&path, "parent").await?]),
                )
                .await?;
            world
                .call(
                    &write_config_key,
                    "__call__",
                    Args::new([
                        path.clone(),
                        text("sessions.auto_prune"),
                        call(world, "builtins:bool", Args::new([enable.clone()])).await?,
                    ]),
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
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.get(&yaml, "YAMLError").await?,
                    configwriteerror.clone(),
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.prune_advisor:logger").await?,
                            "warning",
                            Args::new([
                                text("Could not save sessions.auto_prune: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_snooze_path",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &{
                                let first_5 = call(
                                    world,
                                    "hermes_cli.prune_advisor:_effective_sessions",
                                    Args::new([home.clone()]),
                                )
                                .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("auto_prune")]),
                        )
                        .await?]),
                )
                .await?,
                &call(world, "builtins:bool", Args::new([enable.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.prune_advisor:run_command`
fn run_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let home = locals.take("home");
        let arg = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = args_.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let sessions = {
            let first_2 = call(
                world,
                "hermes_cli.prune_advisor:_effective_sessions",
                Args::new([home.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        let state = if world
            .is_true(
                &world
                    .call(&sessions, "get", Args::new([text("auto_prune")]))
                    .await?,
            )
            .await?
        {
            text("on")
        } else {
            text("off")
        };
        if (contains(
            world,
            &set(
                world,
                vec![
                    text("on"),
                    text("off"),
                    text("enable"),
                    text("disable"),
                    text("yes"),
                    text("no"),
                    text("later"),
                    text("snooze"),
                ],
            )
            .await?,
            &arg,
        )
        .await?)
            && world
                .is_true(&call(world, "hermes_cli.prune_advisor:managed", Args::default()).await?)
                .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("Auto-prune is ");
                shown_3 += &shown(world, &state, ' ', "").await?;
                shown_3.push_str(", set by your administrator; it cannot be changed here.");
                Val::from(shown_3)
            });
        }
        if contains(
            world,
            &set(world, vec![text("on"), text("enable"), text("yes")]).await?,
            &arg,
        )
        .await?
        {
            return Ok(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.prune_advisor:decide",
                            Args::new([Val::Bool(true), home.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    text(
                        "Auto-prune is on: ended sessions inactive past retention_days are deleted once a day.",
                    )
                } else {
                    world
                        .look_up("hermes_cli.prune_advisor:_SAVE_FAILED")
                        .await?
                },
            );
        }
        if contains(
            world,
            &set(world, vec![text("off"), text("disable"), text("no")]).await?,
            &arg,
        )
        .await?
        {
            return Ok(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.prune_advisor:decide",
                            Args::new([Val::Bool(false), home.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    text(
                        "Auto-prune is off and you will not be asked again. `hermes sessions prune` still works any time.",
                    )
                } else {
                    world
                        .look_up("hermes_cli.prune_advisor:_SAVE_FAILED")
                        .await?
                },
            );
        }
        if contains(
            world,
            &set(world, vec![text("later"), text("snooze")]).await?,
            &arg,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.prune_advisor:snooze",
                Args::new([home.clone()]),
            )
            .await?;
            return Ok(text(
                "OK, I'll ask again in a week if the disk is still low.",
            ));
        }
        let chosen = if world
            .is_true(&call(world, "hermes_cli.prune_advisor:managed", Args::default()).await?)
            .await?
        {
            text("set by your administrator")
        } else {
            if !contains(world, &sessions, &text("auto_prune")).await? {
                text("default")
            } else {
                text("your setting")
            }
        };
        let snap = call(
            world,
            "hermes_cli.prune_advisor:disk_snapshot",
            Args::new([home.clone()]),
        )
        .await?;
        let disk = if world.is_true(&snap).await? {
            {
                let mut shown_4 = String::new();
                shown_4.push_str(" state.db ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&snap, "db_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("; ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&snap, "free_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" free of ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.prune_advisor:_gb",
                        Args::new([world.get(&snap, "total_bytes").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4 += &shown(
                    world,
                    &if world.is_true(&world.get(&snap, "low").await?).await? {
                        text(" (low)")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(".");
                Val::from(shown_4)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("Auto-prune is ");
            shown_5 += &shown(world, &state, ' ', "").await?;
            shown_5.push_str(" (");
            shown_5 += &shown(world, &chosen, ' ', "").await?;
            shown_5.push_str("), retention ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.prune_advisor:_retention_days",
                    Args::new([sessions.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(" days.");
            shown_5 += &shown(world, &disk, ' ', "").await?;
            shown_5.push_str(" Usage: /autoprune on | off | later");
            Val::from(shown_5)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.prune_advisor:DiskSnapshot.low",
        disk_snapshot_low
    ),
    code!("hermes_cli.prune_advisor:Advice.helps", advice_helps),
    code!("hermes_cli.prune_advisor:_home", home),
    code!("hermes_cli.prune_advisor:disk_snapshot", disk_snapshot),
    code!(
        "hermes_cli.prune_advisor:_effective_sessions",
        effective_sessions
    ),
    code!("hermes_cli.prune_advisor:_retention_days", retention_days),
    code!("hermes_cli.prune_advisor:undecided", undecided),
    code!("hermes_cli.prune_advisor:_snooze_path", snooze_path),
    code!("hermes_cli.prune_advisor:snoozed", snoozed),
    code!("hermes_cli.prune_advisor:snooze", snooze),
    code!("hermes_cli.prune_advisor:should_ask", should_ask),
    code!("hermes_cli.prune_advisor:advise", advise),
    code!("hermes_cli.prune_advisor:_read_estimate", read_estimate),
    code!("hermes_cli.prune_advisor:_store_estimate", store_estimate),
    code!(
        "hermes_cli.prune_advisor:_cached_total_bytes",
        cached_total_bytes
    ),
    code!("hermes_cli.prune_advisor:_gb", gb),
    code!("hermes_cli.prune_advisor:_sessions", sessions),
    code!("hermes_cli.prune_advisor:advice_lines", advice_lines),
    code!("hermes_cli.prune_advisor:notice_payload", notice_payload),
    code!("hermes_cli.prune_advisor:answered", answered),
    code!("hermes_cli.prune_advisor:notice_due", notice_due),
    code!("hermes_cli.prune_advisor:managed", managed),
    code!("hermes_cli.prune_advisor:decide", decide),
    code!("hermes_cli.prune_advisor:run_command", run_command),
];
