//! `agent.turn_facade_lease` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.turn_facade_lease:DurableTurnLease.__init__`
fn durable_turn_lease_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let agent = locals.take("agent");
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        let expires_at = locals.take("expires_at");
        let persistence = locals.take("persistence");
        world.set(&this, "agent", agent.clone()).await?;
        world.set(&this, "db", db.clone()).await?;
        world.set(&this, "persistence", persistence.clone()).await?;
        world.set(&this, "session_id", session_id.clone()).await?;
        world.set(&this, "holder", holder.clone()).await?;
        world
            .set(
                &this,
                "_authority_deadline",
                if expires_at.is_none() {
                    op(
                        world,
                        Op::Add,
                        &call(world, "time:time", Args::default()).await?,
                        &world
                            .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                            .await?,
                    )
                    .await?
                } else {
                    expires_at.clone()
                },
            )
            .await?;
        world
            .set(
                &this,
                "stop",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "refresh_interval",
                call(
                    world,
                    "builtins:float",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            agent.clone(),
                            text("_session_turn_lease_refresh_interval"),
                            Val::Float(60.0),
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
        world.set(&this, "turn_active", Val::Bool(false)).await?;
        world.set(&this, "interrupt_message", Val::None).await?;
        world.set(&this, "watchdog", Val::None).await?;
        world.set(&this, "timer_handles", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease._current_session_id`
fn durable_turn_lease_current_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "agent").await?,
                    text("session_id"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&this, "session_id").await?
            }
        })
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.build_threads`
fn durable_turn_lease_build_threads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut liveness_config = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            liveness_config = {
                let first_2 = world
                    .call(&load_config_readonly, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    liveness_config = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let turn_liveness = world.look_up("agent.turn_liveness").await?;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(
                    &turn_liveness,
                    "resolve_turn_liveness_settings",
                    Args::new([liveness_config.clone()]),
                )
                .await?,
        )
        .await?;
        let timeout_s = part_4;
        let poll_s = part_5;
        if !timeout_s.is_none() {
            world
                .set(
                    &this,
                    "watchdog",
                    world
                        .call(
                            &turn_liveness,
                            "TurnLivenessWatchdog",
                            Args::new([world.get(&this, "agent").await?])
                                .with(
                                    "session_id",
                                    world
                                        .call(&this, "_current_session_id", Args::default())
                                        .await?,
                                )
                                .with("timeout_s", timeout_s.clone())
                                .with("poll_s", poll_s.clone())
                                .with("stop_event", world.get(&this, "stop").await?)
                                .with(
                                    "activity_lock",
                                    world
                                        .call(
                                            &world.get(&this, "agent").await?,
                                            "_liveness_activity_lock",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .with("is_turn_active", world.get(&this, "is_turn_active").await?)
                                .with(
                                    "commit_abort",
                                    world.get(&this, "commit_liveness_abort").await?,
                                )
                                .with("deactivate_turn", world.get(&this, "stop_refresher").await?),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.start`
fn durable_turn_lease_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "turn_active", Val::Bool(true)).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&this, "agent").await?,
                "_touch_activity",
                Args::new([text("starting new turn")]),
            )
            .await?;
        let arm_turn = world
            .look_up("hermes_cli.observability.shared_metrics_process:arm_turn")
            .await?;
        world
            .call(
                &arm_turn,
                "__call__",
                Args::new([world.get(&this, "agent").await?]),
            )
            .await?;
        let schedule = world.look_up("agent.periodic_scheduler:schedule").await?;
        world
            .call(
                &world.get(&this, "timer_handles").await?,
                "append",
                Args::new([world
                    .call(
                        &schedule,
                        "__call__",
                        Args::new([
                            world.get(&this, "refresh_tick").await?,
                            world.get(&this, "refresh_interval").await?,
                        ]),
                    )
                    .await?]),
            )
            .await?;
        if !world.get(&this, "watchdog").await?.is_none() {
            world
                .call(
                    &world.get(&this, "timer_handles").await?,
                    "append",
                    Args::new([world
                        .call(
                            &world.get(&this, "watchdog").await?,
                            "schedule",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.stop_refresher`
fn durable_turn_lease_stop_refresher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "turn_active", Val::Bool(false)).await?;
            world
                .call(&world.get(&this, "stop").await?, "set", Args::default())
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

/// `agent.turn_facade_lease:DurableTurnLease.join_threads`
fn durable_turn_lease_join_threads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        let mut each_1 = Each::of(world, &world.get(&this, "timer_handles").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let handle = thing_2;
            world
                .call(
                    &handle,
                    "cancel",
                    Args::default().with("wait", timeout.clone()),
                )
                .await?;
        }
        let [part_3, part_4] = unpack(world, &Val::tuple([list(vec![]), Val::None])).await?;
        world.set(&this, "timer_handles", part_3).await?;
        world.set(&this, "watchdog", part_4).await?;
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease._release_row`
fn durable_turn_lease_release_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "persistence").await?.is_none() {
            world
                .call(
                    &world.get(&this, "persistence.coordination").await?,
                    "release_turn_lease",
                    Args::default()
                        .with("session_id", world.get(&this, "session_id").await?)
                        .with("holder", world.get(&this, "holder").await?),
                )
                .await?;
        } else {
            world
                .call(
                    &world.get(&this, "db").await?,
                    "release_session_turn_lease",
                    Args::new([
                        world.get(&this, "session_id").await?,
                        world.get(&this, "holder").await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.release`
fn durable_turn_lease_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let agent = world.get(&this, "agent").await?;
        let mut done_1 = block(async {
            world.call(&this, "_release_row", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("agent.turn_facade_lease:logger").await?, "error", Args::new([text("Failed to release session turn lease (retrying every %.0fs until it lands or expires): %s"), world.look_up("agent.turn_facade_lease:_RELEASE_RETRY_S").await?, world.get(&this, "session_id").await?]).with("exc_info", error_2.clone())).await?;
let schedule = world.look_up("agent.periodic_scheduler:schedule").await?;
world.call(&schedule, "__call__", Args::new([world.get(&this, "_retry_release").await?, world.look_up("agent.turn_facade_lease:_RELEASE_RETRY_S").await?])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    agent.clone(),
                    text("_active_session_turn_lease_holder"),
                    Val::None,
                ]),
            )
            .await?,
            &world.get(&this, "holder").await?,
        )
        .await?
        {
            world
                .set(&agent, "_active_session_turn_lease_holder", Val::None)
                .await?;
            world
                .set(&agent, "_active_session_turn_lease_ttl_seconds", Val::None)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:DurableTurnLease._retry_release`
fn durable_turn_lease_retry_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &call(world, "time:time", Args::default()).await?,
            &world.get(&this, "_authority_deadline").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            world.call(&this, "_release_row", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple({
                    let mut all_3 = Vec::new();
                    all_3.push(world.name("builtins:OSError")?);
                    all_3.push(world.look_up("sqlite3:Error").await?);
                    all_3.extend(
                        world
                            .items(
                                &world
                                    .look_up("agent.turn_facade_lease:STORE_FAILURES")
                                    .await?,
                            )
                            .await?,
                    );
                    all_3
                }),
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
        world
            .call(
                &world.look_up("agent.turn_facade_lease:logger").await?,
                "info",
                Args::new([
                    text("Released session turn lease after a refused release: %s"),
                    world.get(&this, "session_id").await?,
                ]),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.is_turn_active`
fn durable_turn_lease_is_turn_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(world.get(&this, "turn_active").await?));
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

/// `agent.turn_facade_lease:DurableTurnLease._interrupt_turn`
fn durable_turn_lease_interrupt_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(
                    &world
                        .call(&world.get(&this, "stop").await?, "is_set", Args::default())
                        .await?,
                )
                .await?
                || !(world
                    .is_true(&world.get(&this, "turn_active").await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .set(&this, "interrupt_message", message.clone())
                .await?;
            let mut done_3 = block(async {
                world
                    .call(
                        &world.get(&this, "agent").await?,
                        "interrupt",
                        Args::new([message.clone()])
                            .with("hard_cancel", Val::Bool(true))
                            .with(
                                "tool_reason",
                                world
                                    .look_up("agent.turn_facade_lease:_REASON_LEASE_LOST")
                                    .await?,
                            ),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        let new_5 = Val::Bool(true);
                        world
                            .set(
                                &world.get(&this, "agent").await?,
                                "_interrupt_requested",
                                new_5,
                            )
                            .await?;
                        let new_6 = message.clone();
                        world
                            .set(
                                &world.get(&this, "agent").await?,
                                "_interrupt_message",
                                new_6,
                            )
                            .await?;
                        let new_7 = world
                            .look_up("agent.turn_facade_lease:_REASON_LEASE_LOST")
                            .await?;
                        world
                            .set(
                                &world.get(&this, "agent").await?,
                                "_tool_interrupt_reason",
                                new_7,
                            )
                            .await?;
                        Ok(Flow::Next)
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

/// `agent.turn_facade_lease:DurableTurnLease.commit_liveness_abort`
fn durable_turn_lease_commit_liveness_abort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let snapshot = locals.take("snapshot");
        let message = locals.take("message");
        let agent = world.get(&this, "agent").await?;
        let mut current_generation = Val::None;
        let scope_1 = world
            .call(&agent, "_liveness_activity_lock", Args::default())
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            current_generation = call(
                world,
                "builtins:getattr",
                Args::new([
                    agent.clone(),
                    text("_turn_liveness_activity_generation"),
                    Val::Int(0),
                ]),
            )
            .await?;
            if !equal(
                world,
                &Val::tuple([
                    current_generation.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("_last_activity_ts"), Val::None]),
                    )
                    .await?,
                ]),
                &Val::tuple([
                    world.get(&snapshot, "generation").await?,
                    world.get(&snapshot, "activity_ts").await?,
                ]),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_3 = world.get(&this, "_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if world
                .is_true(
                    &world
                        .call(&world.get(&this, "stop").await?, "is_set", Args::default())
                        .await?,
                )
                .await?
                || !(world
                    .is_true(&world.get(&this, "turn_active").await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut published = Val::None;
        let mut done_5 = block(async {
            published = world
                .call(
                    &agent,
                    "interrupt",
                    Args::new([message.clone()])
                        .with("hard_cancel", Val::Bool(true))
                        .with("tool_reason", text("turn liveness watchdog"))
                        .with("require_generation", current_generation.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    world
                        .call(
                            &world.look_up("agent.turn_facade_lease:logger").await?,
                            "debug",
                            Args::new([text(
                                "Turn liveness abort interrupt raised; declining the abort",
                            )])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    published = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if matches!(published.clone(), Val::Bool(false)) {
            return Ok(Val::Bool(false));
        }
        let scope_7 = world.get(&this, "_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            world
                .set(&this, "interrupt_message", message.clone())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.clear_interrupt`
fn durable_turn_lease_clear_interrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = world.get(&this, "interrupt_message").await?;
        if !world.is_true(&message).await? {
            return Ok(Val::None);
        }
        let agent = world.get(&this, "agent").await?;
        let set_interrupt = world.look_up("tools.context:set_interrupt").await?;
        let scope_1 = {
            let first_3 = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("_pending_redirect_lock"), Val::None]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(
                    world,
                    "agent.turn_facade_lease:nullcontext",
                    Args::default(),
                )
                .await?
            }
        };
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_interrupt_message"), Val::None]),
                )
                .await?,
                &message,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .set(&agent, "_interrupt_requested", Val::Bool(false))
                .await?;
            world.set(&agent, "_interrupt_message", Val::None).await?;
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            agent.clone(),
                            text("_hard_interrupt_requested"),
                            call(world, "threading:Event", Args::default()).await?,
                        ]),
                    )
                    .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .set(&agent, "_interrupt_thread_signal_pending", Val::Bool(false))
                .await?;
            if !world.get(&agent, "_execution_thread_id").await?.is_none() {
                world
                    .call(
                        &set_interrupt,
                        "__call__",
                        Args::new([
                            Val::Bool(false),
                            world.get(&agent, "_execution_thread_id").await?,
                        ]),
                    )
                    .await?;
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

/// `agent.turn_facade_lease:DurableTurnLease._stop_on_exhausted_authority`
fn durable_turn_lease_stop_on_exhausted_authority(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.look_up("agent.turn_facade_lease:logger").await?,
                "warning",
                Args::new([
                    text("Session turn lease refresh stayed locked through its lifetime: %s"),
                    world
                        .call(&this, "_current_session_id", Args::default())
                        .await?,
                ]),
            )
            .await?;
        world.call(&this, "_interrupt_turn", Args::new([text("Session turn lease could not be refreshed; stopping to protect the transcript.")])).await?;
        Ok(Val::Bool(false))
    })
}

/// `agent.turn_facade_lease:DurableTurnLease.refresh_tick`
fn durable_turn_lease_refresh_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(&world.get(&this, "stop").await?, "is_set", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let started = call(world, "time:time", Args::default()).await?;
        let patience = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &world.get(&this, "_authority_deadline").await?,
                &world
                    .look_up("agent.turn_facade_lease:_REFRESH_EXPIRY_MARGIN_S")
                    .await?,
            )
            .await?,
            &started,
        )
        .await?;
        if ordered(world, &patience, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return world
                .call(&this, "_stop_on_exhausted_authority", Args::default())
                .await;
        }
        let patience_s = call(
            world,
            "builtins:min",
            Args::new([
                world
                    .look_up("agent.turn_facade_lease:_REFRESH_WRITE_PATIENCE_S")
                    .await?,
                patience.clone(),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            if world
                .is_true(&if !world.get(&this, "persistence").await?.is_none() {
                    world
                        .call(
                            &world.get(&this, "persistence.coordination").await?,
                            "refresh_turn_lease",
                            Args::default()
                                .with(
                                    "session_id",
                                    world
                                        .call(&this, "_current_session_id", Args::default())
                                        .await?,
                                )
                                .with("holder", world.get(&this, "holder").await?)
                                .with(
                                    "ttl_seconds",
                                    world
                                        .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                                        .await?,
                                )
                                .with("patience_s", patience_s.clone()),
                        )
                        .await?
                } else {
                    world
                        .call(
                            &world.get(&this, "db").await?,
                            "refresh_session_turn_lease",
                            Args::new([
                                world
                                    .call(&this, "_current_session_id", Args::default())
                                    .await?,
                                world.get(&this, "holder").await?,
                            ])
                            .with(
                                "ttl_seconds",
                                world
                                    .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                                    .await?,
                            )
                            .with("patience_s", patience_s.clone()),
                        )
                        .await?
                })
                .await?
            {
                world
                    .set(
                        &this,
                        "_authority_deadline",
                        op(
                            world,
                            Op::Add,
                            &started,
                            &world
                                .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                                .await?,
                        )
                        .await?,
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            if world
                .is_true(
                    &world
                        .call(&world.get(&this, "stop").await?, "is_set", Args::default())
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &world.look_up("agent.turn_facade_lease:logger").await?,
                    "error",
                    Args::new([
                        text("Lost session turn lease while turn is active: %s"),
                        world
                            .call(&this, "_current_session_id", Args::default())
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_interrupt_turn",
                    Args::new([text(
                        "Session turn lease lost; stopping to protect the transcript.",
                    )]),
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
if world.is_true(&world.call(&world.get(&this, "stop").await?, "is_set", Args::default()).await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let is_lock_contention = world.look_up("storage_errors:is_lock_contention").await?;
if world.is_true(&world.call(&is_lock_contention, "__call__", Args::new([exc.clone()])).await?).await? {
if ordered(world, &op(world, Op::Add, &op(world, Op::Add, &call(world, "time:time", Args::default()).await?, &world.get(&this, "refresh_interval").await?).await?, &world.look_up("agent.turn_facade_lease:_REFRESH_EXPIRY_MARGIN_S").await?).await?, &world.get(&this, "_authority_deadline").await?, std::cmp::Ordering::is_ge).await? {
return Ok(Flow::Return(world.call(&this, "_stop_on_exhausted_authority", Args::default()).await?));
}
world.call(&world.look_up("agent.turn_facade_lease:logger").await?, "warning", Args::new([text("Session turn lease refresh hit a SQLite lock; will retry: %s"), world.call(&this, "_current_session_id", Args::default()).await?])).await?;
return Ok(Flow::Return(Val::None));
}
world.call(&world.look_up("agent.turn_facade_lease:logger").await?, "warning", Args::new([text("Failed to refresh session turn lease: %s"), world.call(&this, "_current_session_id", Args::default()).await?]).with("exc_info", error_2.clone())).await?;
world.call(&this, "_interrupt_turn", Args::new([text("Session turn lease could not be refreshed; stopping to protect the transcript.")])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `agent.turn_facade_lease:_committed_lease_expiry`
fn committed_lease_expiry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        let floor = locals.take("floor");
        if !store.is_none() {
            let mut done_1 = block(async {
                let committed = world
                    .call(
                        &world.get(&store, "coordination").await?,
                        "turn_lease_expires_at",
                        Args::default()
                            .with("session_id", session_id.clone())
                            .with("holder", holder.clone()),
                    )
                    .await?;
                if world
                    .is_instance(
                        &committed,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    )
                    .await?
                {
                    return Ok(Flow::Return(
                        call(world, "builtins:float", Args::new([committed.clone()])).await?,
                    ));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
world.call(&world.look_up("agent.turn_facade_lease:logger").await?, "debug", Args::new([text("Could not read the admitted turn lease expiry; using the pre-acquire floor")]).with("exc_info", error_2.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        op(
            world,
            Op::Add,
            &floor,
            &world
                .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                .await?,
        )
        .await
    })
}

/// `agent.turn_facade_lease:_durable_session_exists`
fn durable_session_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let store = locals.take("store");
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !if !store.is_none() {
                    world
                        .call(
                            &world.get(&store, "sessions").await?,
                            "get",
                            Args::new([session_id.clone()]),
                        )
                        .await?
                } else {
                    world
                        .call(&db, "get_session", Args::new([session_id.clone()]))
                        .await?
                }
                .is_none(),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("agent.turn_facade_lease:logger").await?, "warning", Args::new([text("Could not check durable session after turn lease admission; row state is unknown")]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::None));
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

/// `agent.turn_facade_lease:admit_durable_turn_lease`
fn admit_durable_turn_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        let session_id = locals.take("session_id");
        let relay_turn_id = locals.take("relay_turn_id");
        let task_context = locals.take("task_context");
        let mut conversation_history = locals.take("conversation_history");
        let db = call(
            world,
            "builtins:getattr",
            Args::new([agent.get(), text("_session_db"), Val::None]),
        )
        .await?;
        let store = call(
            world,
            "agent.turn_facade_lease:agent_interface",
            Args::new([agent.get()]),
        )
        .await?;
        let admission = call(
            world,
            "agent.turn_facade_lease:TurnLeaseAdmission",
            Args::default().with("conversation_history", conversation_history.clone()),
        )
        .await?;
        if db.is_none() || !world.is_true(&session_id).await? {
            return Ok(admission.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.get(), text("_persist_disabled"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
            || (store.is_none()
                && !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:callable",
                            Args::new([call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(world, "builtins:type", Args::new([db.clone()])).await?,
                                    text("acquire_session_turn_lease"),
                                    Val::None,
                                ]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?))
        {
            return Ok(admission.clone());
        }
        let holder = {
            let mut shown_1 = String::new();
            shown_1.push_str("pid=");
            shown_1 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "agent.turn_facade_lease:holder_namespace_token",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(":turn=");
            shown_1 += &shown(world, &relay_turn_id, ' ', "").await?;
            shown_1.push_str(":platform=");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = item(world, &task_context, &text("platform")).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("unknown")
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let mut adoption = world.get(&agent.get(), "_adopted_turn").await?;
        if !adoption.is_none() {
            let new_3 = Val::None;
            world.set(&agent.get(), "_adopted_turn", new_3).await?;
            if is_same(
                &item(world, &adoption, &Val::Int(0)).await?,
                &world.get(&agent.get(), "_pending_cli_user_message").await?,
            ) {
                let new_4 = Val::None;
                world
                    .set(&agent.get(), "_pending_cli_user_message", new_4)
                    .await?;
            } else {
                adoption = Val::None;
            }
        }
        let reload_needed = Shared::of(Val::Bool(!adoption.is_none()));
        let announced = Shared::of(Val::Bool(false));
        let on_contended = world.closure(
            "agent.turn_facade_lease:admit_durable_turn_lease.<locals>._on_contended",
            &[],
            admit_durable_turn_lease_on_contended,
            vec![],
            &[("reload_needed", &reload_needed)],
        );
        let on_wait = world.closure(
            "agent.turn_facade_lease:admit_durable_turn_lease.<locals>._on_wait",
            &[],
            admit_durable_turn_lease_on_wait,
            vec![Param {
                name: "elapsed",
                kind: "",
                default: None,
            }],
            &[
                ("agent", &agent),
                ("announced", &announced),
                ("reload_needed", &reload_needed),
            ],
        );
        let authority_floor = call(world, "time:time", Args::default()).await?;
        let wait = call(
            world,
            "builtins:dict",
            Args::default()
                .with(
                    "ttl_seconds",
                    world
                        .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
                        .await?,
                )
                .with(
                    "wait_seconds",
                    world
                        .look_up("agent.turn_facade_lease:LEASE_WAIT_SECONDS")
                        .await?,
                )
                .with("on_wait", on_wait.clone())
                .with("on_contended", on_contended.clone())
                .with(
                    "should_abort",
                    world.closure(
                        "agent.turn_facade_lease:admit_durable_turn_lease.<locals>.<lambda>",
                        &[],
                        admit_durable_turn_lease_lambda,
                        vec![],
                        &[("agent", &agent)],
                    ),
                ),
        )
        .await?;
        let mut acquired = Val::None;
        if !store.is_none() {
            let acquire_turn_lease_waiting = world
                .look_up("persistence.authority.coordination:acquire_turn_lease_waiting")
                .await?;
            acquired = world
                .call(
                    &acquire_turn_lease_waiting,
                    "__call__",
                    Args::new([world.get(&store, "coordination").await?])
                        .with("session_id", session_id.clone())
                        .with("holder", holder.clone())
                        .all_named(&wait, world)
                        .await?,
                )
                .await?;
        } else {
            acquired = world
                .call(
                    &db,
                    "acquire_session_turn_lease",
                    Args::new([session_id.clone(), holder.clone()])
                        .all_named(&wait, world)
                        .await?,
                )
                .await?;
        }
        if !world.is_true(&acquired).await? {
            if world.is_true(&adoption).await? {
                conversation_history = list({
                    let mut all_5 = Vec::new();
                    all_5.extend(
                        world
                            .items(&{
                                let first_6 = conversation_history.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?,
                    );
                    all_5.extend(world.items(&adoption).await?);
                    all_5
                });
                world
                    .set(&admission, "input_already_stored", Val::Bool(true))
                    .await?;
            }
            world
                .set(
                    &admission,
                    "early_result",
                    call(
                        world,
                        "agent.turn_facade_lease:_lease_not_acquired_result",
                        Args::new([
                            agent.get(),
                            session_id.clone(),
                            conversation_history.clone(),
                        ])
                        .with("waited", announced.get()),
                    )
                    .await?,
                )
                .await?;
            if world.is_true(&adoption).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&admission, "early_result").await?,
                                "get",
                                Args::new([text("failed")]),
                            )
                            .await?,
                    )
                    .await?
            {
                let new_7 = Val::Bool(false);
                put_item(
                    world,
                    &world.get(&admission, "early_result").await?,
                    &text("failure_retryable"),
                    new_7,
                )
                .await?;
            }
            return Ok(admission.clone());
        }
        let lease = call(
            world,
            "agent.turn_facade_lease:DurableTurnLease",
            Args::new([agent.get(), db.clone(), session_id.clone(), holder.clone()])
                .with(
                    "expires_at",
                    call(
                        world,
                        "agent.turn_facade_lease:_committed_lease_expiry",
                        Args::new([
                            store.clone(),
                            session_id.clone(),
                            holder.clone(),
                            authority_floor.clone(),
                        ]),
                    )
                    .await?,
                )
                .with("persistence", store.clone()),
        )
        .await?;
        let new_8 = holder.clone();
        world
            .set(&agent.get(), "_active_session_turn_lease_holder", new_8)
            .await?;
        let new_9 = world
            .look_up("agent.turn_facade_lease:LEASE_TTL_SECONDS")
            .await?;
        world
            .set(
                &agent.get(),
                "_active_session_turn_lease_ttl_seconds",
                new_9,
            )
            .await?;
        let mut done_10 = block(async {
let durable = call(world, "agent.turn_facade_lease:_durable_session_exists", Args::new([db.clone(), store.clone(), session_id.clone()])).await?;
if world.is_true(&durable).await? && (!matches!(call(world, "builtins:getattr", Args::new([agent.get(), text("_session_db_reserved"), Val::Bool(false)])).await?, Val::Bool(true))) {
let new_11 = Val::Bool(true);
world.set(&agent.get(), "_session_db_created", new_11).await?;
}
let mut reloaded = list(vec![]);
if world.is_true(&reload_needed.get()).await? && (!matches!(durable.clone(), Val::Bool(false))) {
if world.is_true(&announced.get()).await? {
world.call(&agent.get(), "_emit_status", Args::new([text("Session is free; loading the latest transcript...")])).await?;
}
let latest_session_id = if !store.is_none() { world.call(&world.get(&store, "lineage").await?, "resolve_resume_target", Args::new([session_id.clone()])).await? } else { world.call(&db, "resolve_resume_session_id", Args::new([session_id.clone()])).await? };
if world.is_true(&latest_session_id).await? {
let new_12 = latest_session_id.clone();
world.set(&agent.get(), "session_id", new_12).await?;
put_item(world, &task_context, &text("session_id"), latest_session_id.clone()).await?;
}
let repair = Val::Bool(adoption.is_none());
if !store.is_none() {
let conversationrequest = world.look_up("persistence.conversation.messages:ConversationRequest").await?;
reloaded = list({ let mut all_13 = Vec::new();
let mut each_14 = Each::of(world, &world.call(&world.get(&store, "messages").await?, "read_conversation", Args::new([world.get(&agent.get(), "session_id").await?, world.call(&conversationrequest, "__call__", Args::default().with("repair_alternation", repair.clone()).with("include_row_ids", Val::Bool(true))).await?])).await?).await?;
while let Some(thing_15) = each_14.next(world).await? {
let m = thing_15;
all_13.push(world.call(&m, "as_openai_message", Args::default()).await?);
}
all_13 });
}
else {
reloaded = world.call(&db, "get_messages_as_conversation", Args::new([world.get(&agent.get(), "session_id").await?]).with("repair_alternation", repair.clone()).with("include_row_ids", Val::Bool(true))).await?;
}
}
if world.is_true(&adoption).await? {
let adopt_unanswered_turn = world.look_up("agent.session_persistence:adopt_unanswered_turn").await?;
let message_uid_or_none = world.look_up("session_rules.turns:message_uid_or_none").await?;
if (!equal(world, &world.get(&agent.get(), "session_id").await?, &session_id).await?) || !(world.is_true(&world.call(&adopt_unanswered_turn, "__call__", Args::new([reloaded.clone(), item(world, &item(world, &adoption, &Val::Int(0)).await?, &text("content")).await?, agent.get()]).with("expected_uids", call(world, "builtins:tuple", Args::new([list({ let mut all_17 = Vec::new();
let mut each_18 = Each::of(world, &adoption).await?;
while let Some(thing_19) = each_18.next(world).await? {
let row = thing_19;
all_17.push(world.call(&message_uid_or_none, "__call__", Args::new([row.clone()])).await?);
}
all_17 })])).await?)).await?).await?) {
world.call(&lease, "release", Args::default()).await?;
world.set(&admission, "early_result", { let new_16 = NewDict::default();
new_16.put(text("messages"), reloaded.clone());
new_16.put(text("api_calls"), Val::Int(0));
new_16.put(text("completed"), Val::Bool(false));
new_16.put(text("failed"), Val::Bool(true));
new_16.put(text("final_response"), text("The conversation changed before the retry. No message was sent."));
new_16.put(text("error"), text("stale_turn_retry"));
new_16.put(text("failure_reason"), text("stale_turn_retry"));
new_16.put(text("failure_retryable"), Val::Bool(false));
new_16.done() }).await?;
return Ok(Flow::Return(admission.clone()));
}
}
if world.is_true(&reload_needed.get()).await? {
if world.is_true(&durable).await? || world.is_true(&reloaded).await? || world.is_true(&adoption).await? {
let persist_after_admission_interrupt = world.look_up("agent.session_persistence:_PERSIST_AFTER_ADMISSION_INTERRUPT").await?;
world.call(&reloaded, "extend", Args::new([list({ let mut all_20 = Vec::new();
let mut each_21 = Each::of(world, &{ let first_23 = conversation_history.clone();
if world.is_true(&first_23).await? { first_23 } else { list(vec![]) } }).await?;
while let Some(thing_22) = each_21.next(world).await? {
let m = thing_22;
if !(world.is_instance(&m, &world.name("builtins:dict")?).await? && world.is_true(&world.call(&m, "get", Args::new([persist_after_admission_interrupt.clone()])).await?).await? && (!contains(world, &m, &text("_row_id")).await?)) { continue; }
all_20.push(m.clone());
}
all_20 })])).await?;
world.set(&admission, "conversation_history", reloaded.clone()).await?;
}
}
world.call(&lease, "build_threads", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_24) = &done_10 {
            let error_24 = error_24.clone();
            if takes(world, &error_24, &world.name("builtins:BaseException")?).await? {
                done_10 = block(async {
                    world.call(&lease, "release", Args::default()).await?;
                    return Err(error_24.clone());
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.set(&admission, "lease", lease.clone()).await?;
        Ok(admission.clone())
    })
}

/// `agent.turn_facade_lease:admit_durable_turn_lease.<locals>._on_contended`
fn admit_durable_turn_lease_on_contended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let _reload_needed = locals.shared("reload_needed");
        _reload_needed.set(Val::Bool(true));
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:admit_durable_turn_lease.<locals>._on_wait`
fn admit_durable_turn_lease_on_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let elapsed = locals.take("elapsed");
        let agent = locals.shared("agent");
        let _announced = locals.shared("announced");
        let _reload_needed = locals.shared("reload_needed");
        let value_1 = Val::Bool(true);
        _reload_needed.set(value_1.clone());
        _announced.set(value_1.clone());
        world.call(&agent.get(), "_emit_status", Args::new([if ordered(world, &elapsed, &Val::Float(1.0), std::cmp::Ordering::is_lt).await? { text("⏳ Another Hermes process is using this session; waiting for it to finish before starting your turn...") } else { { let mut shown_2 = String::new();
shown_2.push_str("⏳ Still waiting for the other Hermes process on this session (");
shown_2 += &shown(world, &call(world, "builtins:int", Args::new([elapsed.clone()])).await?, ' ', "").await?;
shown_2.push_str("s)...");
Val::from(shown_2) } }])).await?;
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:admit_durable_turn_lease.<locals>.<lambda>`
fn admit_durable_turn_lease_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        Ok(call(
            world,
            "builtins:getattr",
            Args::new([agent.get(), text("_interrupt_requested"), Val::Bool(false)]),
        )
        .await?)
    })
}

/// `agent.turn_facade_lease:carry_unadmitted_user_message`
fn carry_unadmitted_user_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let early_result = locals.take("early_result");
        let user_message = locals.take("user_message");
        let persist_user_message = locals.take("persist_user_message");
        let timestamp = locals.take("timestamp");
        let display_kind = locals.take("display_kind");
        let display_metadata = locals.take("display_metadata");
        let platform_id = locals.take("platform_id");
        let hard_interrupted = world
            .call(
                &early_result,
                "pop",
                Args::new([text("_hard_interrupted"), Val::Bool(false)]),
            )
            .await?;
        if world.is_true(&hard_interrupted).await?
            || !(world
                .is_true(
                    &world
                        .call(&early_result, "get", Args::new([text("interrupted")]))
                        .await?,
                )
                .await?)
            || (contains(world, &Val::tuple([Val::None, text("")]), &user_message).await?)
        {
            return Ok(Val::None);
        }
        let append_message = world
            .look_up("agent.message_metadata:append_message")
            .await?;
        let persist_after_admission_interrupt = world
            .look_up("agent.session_persistence:_PERSIST_AFTER_ADMISSION_INTERRUPT")
            .await?;
        let mut durable_content = user_message.clone();
        if !persist_user_message.is_none()
            && (!(world
                .is_instance(&user_message, &world.name("builtins:list")?)
                .await?)
                || world
                    .is_instance(&persist_user_message, &world.name("builtins:list")?)
                    .await?)
        {
            durable_content = persist_user_message.clone();
        }
        let deferred_user = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), text("user"));
            new_1.put(text("content"), durable_content.clone());
            new_1.put(persist_after_admission_interrupt.clone(), Val::Bool(true));
            new_1.done()
        };
        if world
            .is_instance(&user_message, &world.name("builtins:str")?)
            .await?
            && (!equal(world, &user_message, &durable_content).await?)
        {
            put_item(
                world,
                &deferred_user,
                &text("api_content"),
                user_message.clone(),
            )
            .await?;
        }
        if world.is_true(&display_kind).await? {
            put_item(
                world,
                &deferred_user,
                &text("display_kind"),
                display_kind.clone(),
            )
            .await?;
        }
        if world.is_true(&display_metadata).await? {
            put_item(
                world,
                &deferred_user,
                &text("display_metadata"),
                display_metadata.clone(),
            )
            .await?;
        }
        if !platform_id.is_none() {
            put_item(
                world,
                &deferred_user,
                &text("platform_message_id"),
                platform_id.clone(),
            )
            .await?;
        }
        world
            .call(
                &append_message,
                "__call__",
                Args::new([
                    item(world, &early_result, &text("messages")).await?,
                    deferred_user.clone(),
                ])
                .with("timestamp", timestamp.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.turn_facade_lease:_lease_not_acquired_result`
fn lease_not_acquired_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let session_id = locals.take("session_id");
        let conversation_history = locals.take("conversation_history");
        let waited = locals.take("waited");
        let base = {
            let new_1 = NewDict::default();
            new_1.put(
                text("messages"),
                call(
                    world,
                    "builtins:list",
                    Args::new([{
                        let first_2 = conversation_history.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(text("api_calls"), Val::Int(0));
            new_1.put(text("completed"), Val::Bool(false));
            new_1.done()
        };
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        agent.clone(),
                        text("_interrupt_requested"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &world.look_up("agent.turn_facade_lease:logger").await?,
                    "info",
                    Args::new([
                        text("session turn lease wait aborted by interrupt: %s"),
                        session_id.clone(),
                    ]),
                )
                .await?;
            let hard_event = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("_hard_interrupt_requested"), Val::None]),
            )
            .await?;
            let hard_interrupted = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_3 = call(
                        world,
                        "builtins:callable",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([hard_event.clone(), text("is_set"), Val::None]),
                        )
                        .await?]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        world.call(&hard_event, "is_set", Args::default()).await?
                    } else {
                        first_3
                    }
                }]),
            )
            .await?;
            let result = {
                let new_4 = NewDict::default();
                new_4.put(text("final_response"), if world.is_true(&waited).await? { text("Stopped waiting for another Hermes process on this session. Your message was not processed.") } else { world.look_up("agent.turn_facade_lease:STOPPED_BEFORE_START").await? });
                new_4.all(&base, world).await?;
                new_4.put(text("interrupted"), Val::Bool(true));
                new_4.done()
            };
            if world.is_true(&hard_interrupted).await? {
                put_item(world, &result, &text("_hard_interrupted"), Val::Bool(true)).await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("_interrupt_message"), Val::None]),
                    )
                    .await?,
                )
                .await?
            {
                put_item(
                    world,
                    &result,
                    &text("interrupt_message"),
                    world.get(&agent, "_interrupt_message").await?,
                )
                .await?;
            }
            let mut done_5 = block(async {
                world
                    .call(&agent, "clear_interrupt", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .set(&agent, "_interrupt_requested", Val::Bool(false))
                            .await?;
                        world.set(&agent, "_interrupt_message", Val::None).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(result.clone());
        }
        let timeout_msg = text(
            "⏳ Another Hermes process kept this session busy too long. Your message was not processed - wait for the other process to finish, then send it again.",
        );
        world
            .call(
                &world.look_up("agent.turn_facade_lease:logger").await?,
                "error",
                Args::new([
                    text("session turn lease wait timed out for %s"),
                    session_id.clone(),
                ]),
            )
            .await?;
        let mut done_7 = block(async {
            world
                .call(&agent, "_emit_warning", Args::new([timeout_msg.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    world
                        .call(
                            &world.look_up("agent.turn_facade_lease:logger").await?,
                            "debug",
                            Args::new([text("Failed to emit session turn lease timeout warning")])
                                .with("exc_info", error_8.clone()),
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
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("final_response"), timeout_msg.clone());
            new_9.all(&base, world).await?;
            new_9.put(text("failed"), Val::Bool(true));
            new_9.put(text("error"), {
                let mut shown_10 = String::new();
                shown_10.push_str("session_turn_lease_timeout:");
                shown_10 += &shown(world, &session_id, ' ', "").await?;
                Val::from(shown_10)
            });
            new_9.put(text("failure_reason"), text("session_busy"));
            new_9.put(text("failure_retryable"), Val::Bool(true));
            new_9.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.turn_facade_lease:DurableTurnLease.__init__",
        durable_turn_lease_init
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease._current_session_id",
        durable_turn_lease_current_session_id
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.build_threads",
        durable_turn_lease_build_threads
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.start",
        durable_turn_lease_start
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.stop_refresher",
        durable_turn_lease_stop_refresher
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.join_threads",
        durable_turn_lease_join_threads
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease._release_row",
        durable_turn_lease_release_row
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.release",
        durable_turn_lease_release
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease._retry_release",
        durable_turn_lease_retry_release
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.is_turn_active",
        durable_turn_lease_is_turn_active
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease._interrupt_turn",
        durable_turn_lease_interrupt_turn
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.commit_liveness_abort",
        durable_turn_lease_commit_liveness_abort
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.clear_interrupt",
        durable_turn_lease_clear_interrupt
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease._stop_on_exhausted_authority",
        durable_turn_lease_stop_on_exhausted_authority
    ),
    code!(
        "agent.turn_facade_lease:DurableTurnLease.refresh_tick",
        durable_turn_lease_refresh_tick
    ),
    code!(
        "agent.turn_facade_lease:_committed_lease_expiry",
        committed_lease_expiry
    ),
    code!(
        "agent.turn_facade_lease:_durable_session_exists",
        durable_session_exists
    ),
    code!(
        "agent.turn_facade_lease:admit_durable_turn_lease",
        admit_durable_turn_lease
    ),
    code!(
        "agent.turn_facade_lease:carry_unadmitted_user_message",
        carry_unadmitted_user_message
    ),
    code!(
        "agent.turn_facade_lease:_lease_not_acquired_result",
        lease_not_acquired_result
    ),
];
