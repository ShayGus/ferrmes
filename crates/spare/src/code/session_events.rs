//! `gateway.session_events` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_events:SessionEvents.__init__`
fn session_events_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "lock",
                call(
                    world,
                    "gateway.session_events:MemoryLock",
                    Args::new([
                        text("session_events"),
                        call(world, "threading:RLock", Args::default()).await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "fanout",
                call(
                    world,
                    "gateway.session_events:FanoutTransport",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_key",
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?;
        let new_1 = Val::Bool(false);
        world
            .set(
                &call(
                    world,
                    "weakref:finalize",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("gateway.session_events:event_replay").await?,
                                "release_key",
                            )
                            .await?,
                        world.get(&this, "_key").await?,
                    ])
                    .with("blocking", Val::Bool(false)),
                )
                .await?,
                "atexit",
                new_1,
            )
            .await?;
        world
            .set(
                &this,
                "epoch",
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?;
        world.set(&this, "sequence", Val::Int(0)).await?;
        world.set(&this, "durable_sequence", Val::Int(0)).await?;
        world.set(&this, "_public_id", Val::None).await?;
        world
            .set(&this, "execution", NewDict::default().done())
            .await?;
        world.set(&this, "turn_segments", Val::None).await?;
        world.set(&this, "settled_turn", Val::None).await?;
        world
            .set(
                &this,
                "observers",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world.set(&this, "on_overflow", Val::None).await?;
        world.set(&this, "_progress", Val::None).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_events:SessionEvents.progress_for`
fn session_events_progress_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let generation = locals.take("generation");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let progress = world.get(&this, "_progress").await?;
            if progress.is_none()
                || (!equal(
                    world,
                    &item(world, &progress, &text("generation")).await?,
                    &generation,
                )
                .await?)
            {
                return Ok(Flow::Return(NewDict::default().done()));
            }
            let tools = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &item(world, &progress, &text("tools")).await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Flow::Return({
                let new_3 = NewDict::default();
                new_3.put(
                    text("progress_at"),
                    item(world, &progress, &text("at")).await?,
                );
                new_3
                    .all(
                        &if world.is_true(&tools).await? {
                            {
                                let new_4 = NewDict::default();
                                new_4.put(text("tool"), item(world, &tools, &Val::Int(-1)).await?);
                                new_4.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_3.done()
            }));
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

/// `gateway.session_events:SessionEvents.tool_records_for`
fn session_events_tool_records_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let generation = locals.take("generation");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let progress = world.get(&this, "_progress").await?;
            if progress.is_none()
                || (!equal(
                    world,
                    &item(world, &progress, &text("generation")).await?,
                    &generation,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::tuple([list(vec![]), Val::Int(0)])));
            }
            return Ok(Flow::Return(Val::tuple([
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 =
                        Each::of(world, &item(world, &progress, &text("done")).await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let record = thing_5;
                        all_3
                            .push(call(world, "builtins:dict", Args::new([record.clone()])).await?);
                    }
                    all_3
                }),
                world
                    .call(&progress, "get", Args::new([text("omitted"), Val::Int(0)]))
                    .await?,
            ])));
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

/// `gateway.session_events:SessionEvents.release`
fn session_events_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("gateway.session_events:event_replay").await?,
                    "release_key",
                    Args::new([world.get(&this, "_key").await?]),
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

/// `gateway.session_events:SessionEvents.watermark`
fn session_events_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "sequence").await?).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("gateway.session_events:event_replay").await?,
                                "latest_seq",
                                Args::new([world.get(&this, "_key").await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .set(
                        &this,
                        "epoch",
                        world
                            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                            .await?,
                    )
                    .await?;
                let value_3 = Val::Int(0);
                world.set(&this, "sequence", value_3.clone()).await?;
                world
                    .set(&this, "durable_sequence", value_3.clone())
                    .await?;
            }
            return Ok(Flow::Return(Val::tuple([
                world.get(&this, "epoch").await?,
                world.get(&this, "sequence").await?,
            ])));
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

/// `gateway.session_events:SessionEvents.durable_watermark`
fn session_events_durable_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::tuple([
                world.get(&this, "epoch").await?,
                world.get(&this, "durable_sequence").await?,
            ])));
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

/// `gateway.session_events:SessionEvents._apply_if_fresh`
fn session_events_apply_if_fresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fence = locals.take("fence");
        let facts = locals.take("facts");
        let apply = locals.take("apply");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(
                world,
                &world
                    .call(&this, "durable_watermark", Args::default())
                    .await?,
                &fence,
            )
            .await?
            {
                return Ok(Flow::Return(
                    world
                        .call(&apply, "__call__", Args::new([facts.clone()]))
                        .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.look_up("gateway.session_events:RETRY").await
    })
}

/// `gateway.session_events:SessionEvents.read_then_lock`
fn session_events_read_then_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let apply = locals.take("apply");
        let reads = locals.take("reads");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([reads.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let fence = world
                .call(&this, "durable_watermark", Args::default())
                .await?;
            let result = world
                .call(
                    &this,
                    "_apply_if_fresh",
                    Args::new([
                        fence.clone(),
                        world.call(&read, "__call__", Args::default()).await?,
                        apply.clone(),
                    ]),
                )
                .await?;
            if !is_same(
                &result,
                &world.look_up("gateway.session_events:RETRY").await?,
            ) {
                return Ok(result.clone());
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "gateway.session_events:Overtaken",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &reads, ' ', "").await?;
                    shown_3.push_str(" reads overtaken by durable frames");
                    Val::from(shown_3)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `gateway.session_events:SessionEvents.read_then_lock_async`
fn session_events_read_then_lock_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let apply = locals.take("apply");
        let reads = locals.take("reads");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([reads.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let fence = world
                .call(&this, "durable_watermark", Args::default())
                .await?;
            let facts = world
                .wait(call(world, "asyncio:to_thread", Args::new([read.clone()])).await?)
                .await?;
            let result = world
                .call(
                    &this,
                    "_apply_if_fresh",
                    Args::new([fence.clone(), facts.clone(), apply.clone()]),
                )
                .await?;
            if !is_same(
                &result,
                &world.look_up("gateway.session_events:RETRY").await?,
            ) {
                return Ok(result.clone());
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "gateway.session_events:Overtaken",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &reads, ' ', "").await?;
                    shown_3.push_str(" reads overtaken by durable frames");
                    Val::from(shown_3)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `gateway.session_events:SessionEvents.publish`
fn session_events_publish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        let payload = locals.take("payload");
        let event_type = locals.take("event_type");
        let execution = locals.take("execution");
        let scope_1 = world.get(&this.get(), "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this.get(), "watermark", Args::default())
                .await?;
            let frame_params = {
                let new_3 = NewDict::default();
                new_3
                    .all(
                        &if execution.is_none() {
                            world.get(&this.get(), "execution").await?
                        } else {
                            execution.clone()
                        },
                        world,
                    )
                    .await?;
                new_3.put(text("type"), event_type.clone());
                new_3.put(text("session_id"), session_id.get());
                new_3.put(
                    text("payload"),
                    if world
                        .is_true(&world.get(&this.get(), "observers").await?)
                        .await?
                    {
                        call(
                            world,
                            "gateway.session_events:deepcopy",
                            Args::new([payload.clone()]),
                        )
                        .await?
                    } else {
                        payload.clone()
                    },
                );
                new_3.put(text("replay_epoch"), world.get(&this.get(), "epoch").await?);
                new_3.done()
            };
            let frame = {
                let new_4 = NewDict::default();
                new_4.put(text("jsonrpc"), text("2.0"));
                new_4.put(text("method"), text("event"));
                new_4.put(text("params"), frame_params.clone());
                new_4.done()
            };
            let mut line = world
                .call(
                    &world.look_up("gateway.session_events:event_replay").await?,
                    "_stamp_event",
                    Args::new([frame.clone()])
                        .with("replay_key", world.get(&this.get(), "_key").await?),
                )
                .await?;
            if ordered(
                world,
                &item(
                    world,
                    &item(world, &frame, &text("params")).await?,
                    &text("seq"),
                )
                .await?,
                &world.get(&this.get(), "sequence").await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                let new_5 = world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?;
                world.set(&this.get(), "epoch", new_5).await?;
                let new_6 = world.get(&this.get(), "epoch").await?;
                put_item(
                    world,
                    &item(world, &frame, &text("params")).await?,
                    &text("replay_epoch"),
                    new_6,
                )
                .await?;
                line = Val::None;
            }
            let new_7 = session_id.get();
            world.set(&this.get(), "_public_id", new_7).await?;
            let new_8 = item(
                world,
                &item(world, &frame, &text("params")).await?,
                &text("seq"),
            )
            .await?;
            world.set(&this.get(), "sequence", new_8).await?;
            if !contains(
                world,
                &world
                    .get(
                        &world.look_up("gateway.session_events:event_replay").await?,
                        "STREAMING_EVENT_TYPES",
                    )
                    .await?,
                &event_type,
            )
            .await?
            {
                let new_9 = world.get(&this.get(), "sequence").await?;
                world.set(&this.get(), "durable_sequence", new_9).await?;
            }
            let overflow = world.closure(
                "gateway.session_events:SessionEvents.publish.<locals>.overflow",
                &[],
                session_events_publish_overflow,
                vec![Param {
                    name: "transport",
                    kind: "",
                    default: None,
                }],
                &[("self", &this), ("session_id", &session_id)],
            );
            let mut delivered = world
                .call(
                    &world.get(&this.get(), "fanout").await?,
                    "write",
                    Args::new([frame.clone()])
                        .with("overflow", overflow.clone())
                        .with("encoded", line.clone()),
                )
                .await?;
            let mut each_10 = Each::of(
                world,
                &call(
                    world,
                    "builtins:tuple",
                    Args::new([world.get(&this.get(), "observers").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let observer = thing_11;
                let mut done_12 = block(async {
                    world
                        .call(&observer, "__call__", Args::new([frame.clone()]))
                        .await?;
                    delivered = Val::Bool(true);
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_13) = &done_12 {
                    let error_13 = error_13.clone();
                    if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                        done_12 = block(async {
                            world
                                .call(
                                    &call(
                                        world,
                                        "logging:getLogger",
                                        Args::new([text("gateway.session_events")]),
                                    )
                                    .await?,
                                    "warning",
                                    Args::new([
                                        text("Session event observer failed for %s"),
                                        session_id.get(),
                                    ])
                                    .with("exc_info", error_13.clone()),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_12? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            return Ok(Flow::Return(delivered.clone()));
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

/// `gateway.session_events:SessionEvents.publish.<locals>.overflow`
fn session_events_publish_overflow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transport = locals.take("transport");
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        if !world.get(&this.get(), "on_overflow").await?.is_none() {
            world
                .call(&this.get(), "on_overflow", Args::new([transport.clone()]))
                .await?;
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("jsonrpc"), text("2.0"));
            new_1.put(text("method"), text("event"));
            new_1.put(text("params"), {
                let new_2 = NewDict::default();
                new_2.put(text("type"), text("session.replay_gap"));
                new_2.put(text("session_id"), session_id.get());
                new_2.put(text("payload"), {
                    let new_3 = NewDict::default();
                    new_3.put(text("replay_epoch"), world.get(&this.get(), "epoch").await?);
                    new_3.put(
                        text("latest_seq"),
                        world.get(&this.get(), "sequence").await?,
                    );
                    new_3.done()
                });
                new_2.done()
            });
            new_1.done()
        })
    })
}

/// `gateway.session_events:SessionEvents.catch_up`
fn session_events_catch_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let transport = locals.take("transport");
        let epoch = locals.take("epoch");
        let sequence = locals.take("sequence");
        let replay = world
            .call(&this, "since", Args::new([epoch.clone(), sequence.clone()]))
            .await?;
        if world
            .is_true(&item(world, &replay, &text("snapshot_required")).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(world, &item(world, &replay, &text("events")).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let frame = thing_2;
            world
                .call(
                    &transport,
                    "write",
                    Args::new([{
                        let new_3 = NewDict::default();
                        new_3.put(text("jsonrpc"), text("2.0"));
                        new_3.put(text("method"), text("event"));
                        new_3.put(text("params"), frame.clone());
                        new_3.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_events:SessionEvents.since`
fn session_events_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let sequence = locals.take("sequence");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world.call(&this, "watermark", Args::default()).await?,
            )
            .await?;
            let current_epoch = part_3;
            let latest = part_4;
            let frames = world
                .call(
                    &world.look_up("gateway.session_events:event_replay").await?,
                    "events_since",
                    Args::new([world.get(&this, "_key").await?, sequence.clone()]),
                )
                .await?;
            let missing = {
                let first_7 = Val::Bool(!equal(world, &epoch, &current_epoch).await?);
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    {
                        let first_6 = Val::Bool(
                            ordered(world, &sequence, &latest, std::cmp::Ordering::is_gt).await?,
                        );
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            {
                                let first_5 = world
                                    .call(
                                        &world
                                            .look_up("gateway.session_events:event_replay")
                                            .await?,
                                        "is_truncated",
                                        Args::new([
                                            world.get(&this, "_key").await?,
                                            sequence.clone(),
                                        ]),
                                    )
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    Val::Bool(
                                        !equal(
                                            world,
                                            &world
                                                .call(
                                                    &world
                                                        .look_up(
                                                            "gateway.session_events:event_replay",
                                                        )
                                                        .await?,
                                                    "latest_seq",
                                                    Args::new([world.get(&this, "_key").await?]),
                                                )
                                                .await?,
                                            &latest,
                                        )
                                        .await?,
                                    )
                                }
                            }
                        }
                    }
                }
            };
            let events = if world.is_true(&missing).await? {
                list(vec![])
            } else {
                list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &frames).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let frame = thing_10;
                        all_8.push(
                            if !equal(
                                world,
                                &world
                                    .call(&frame, "get", Args::new([text("session_id")]))
                                    .await?,
                                &world.get(&this, "_public_id").await?,
                            )
                            .await?
                            {
                                {
                                    let new_11 = NewDict::default();
                                    new_11.all(&frame, world).await?;
                                    new_11.put(
                                        text("session_id"),
                                        world.get(&this, "_public_id").await?,
                                    );
                                    new_11.done()
                                }
                            } else {
                                frame.clone()
                            },
                        );
                    }
                    all_8
                })
            };
            return Ok(Flow::Return({
                let new_12 = NewDict::default();
                new_12.put(text("events"), events.clone());
                new_12.put(text("latest_seq"), latest.clone());
                new_12.put(text("last_sequence"), latest.clone());
                new_12.put(text("epoch"), current_epoch.clone());
                new_12.put(text("replay_epoch"), current_epoch.clone());
                new_12.put(text("truncated"), missing.clone());
                new_12.put(text("snapshot_required"), missing.clone());
                new_12.put(
                    text("count"),
                    call(world, "builtins:len", Args::new([events.clone()])).await?,
                );
                new_12.done()
            }));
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

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_events:SessionEvents.__init__",
        session_events_init
    ),
    code!(
        "gateway.session_events:SessionEvents.progress_for",
        session_events_progress_for
    ),
    code!(
        "gateway.session_events:SessionEvents.tool_records_for",
        session_events_tool_records_for
    ),
    code!(
        "gateway.session_events:SessionEvents.release",
        session_events_release
    ),
    code!(
        "gateway.session_events:SessionEvents.watermark",
        session_events_watermark
    ),
    code!(
        "gateway.session_events:SessionEvents.durable_watermark",
        session_events_durable_watermark
    ),
    code!(
        "gateway.session_events:SessionEvents._apply_if_fresh",
        session_events_apply_if_fresh
    ),
    code!(
        "gateway.session_events:SessionEvents.read_then_lock",
        session_events_read_then_lock
    ),
    code!(
        "gateway.session_events:SessionEvents.read_then_lock_async",
        session_events_read_then_lock_async
    ),
    code!(
        "gateway.session_events:SessionEvents.publish",
        session_events_publish
    ),
    code!(
        "gateway.session_events:SessionEvents.catch_up",
        session_events_catch_up
    ),
    code!(
        "gateway.session_events:SessionEvents.since",
        session_events_since
    ),
];
