//! `hermes_cli.observability.shared_metrics_busy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_busy:wait_bucket`
fn wait_bucket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut seconds = locals.take("seconds");
        if seconds.is_none() {
            return Ok(text("never"));
        }
        seconds = call(
            world,
            "builtins:max",
            Args::new([Val::Float(0.0), seconds.clone()]),
        )
        .await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_busy:_WAIT_THRESHOLDS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let limit = part_5;
                let label = part_6;
                if !(ordered(world, &seconds, &limit, std::cmp::Ordering::is_lt).await?) {
                    continue;
                }
                found_1 = Some(label.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text("gte_10m"),
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_busy:busy_arrival_fields`
fn busy_arrival_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let disposition = locals.take("disposition");
        let seconds = locals.take("seconds");
        let platform_2 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_platform")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("disposition"), if contains(world, &world.look_up("hermes_cli.observability.shared_metrics_busy:BUSY_ARRIVAL_DISPOSITIONS").await?, &disposition).await? { disposition.clone() } else { text("other") });
            new_1.put(
                text("platform"),
                world
                    .call(&platform_2, "__call__", Args::new([platform.clone()]))
                    .await?,
            );
            new_1.put(
                text("wait_bucket"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_busy:wait_bucket",
                    Args::new([seconds.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_Arrival.__init__`
fn arrival_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let home = locals.take("home");
        world
            .set(
                &this,
                "arrived",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([platform.clone(), home.clone()])).await?;
        world.set(&this, "platform", part_1).await?;
        world.set(&this, "home", part_2).await?;
        world.set(&this, "disposition", text("queued")).await?;
        world.set(&this, "admitting", Val::Bool(false)).await?;
        world.set(&this, "admission_id", Val::None).await?;
        world.set(&this, "merged", list(vec![])).await?;
        world.set(&this, "done", Val::Bool(false)).await?;
        world.set(&this, "parked", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_tag`
fn tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let tag = call(
            world,
            "builtins:getattr",
            Args::new([event.clone(), text("_busy_arrival"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(
                    &tag,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_Arrival")
                        .await?,
                )
                .await?
                && !(world.is_true(&world.get(&tag, "done").await?).await?)
            {
                tag.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_busy:stamp_busy_arrival`
fn stamp_busy_arrival(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let event = locals.take("event");
        if (!call(
            world,
            "builtins:getattr",
            Args::new([event.clone(), text("_busy_arrival"), Val::None]),
        )
        .await?
        .is_none())
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), text("internal"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(&world.call(&event, "get_command", Args::default()).await?)
                .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let identity_of = world
                .look_up("gateway.session_identity:identity_of")
                .await?;
            let source_platform = world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_source_platform")
                .await?;
            let identity = world
                .call(
                    &identity_of,
                    "__call__",
                    Args::new([world.get(&event, "source").await?]),
                )
                .await?;
            let home = if !identity.is_none() {
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&identity, "runtime_home").await?]),
                )
                .await?
            } else {
                Val::None
            };
            world
                .set(
                    &event,
                    "_busy_arrival",
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_busy:_Arrival",
                        Args::new([
                            world
                                .call(
                                    &source_platform,
                                    "__call__",
                                    Args::new([
                                        adapter.clone(),
                                        call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([
                                                world.get(&event, "source").await?,
                                                text("chat_id"),
                                                Val::None,
                                            ]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            home.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_busy:logger")
                                .await?,
                            "debug",
                            Args::new([text("Busy arrival not stamped")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_busy_merged`
fn note_busy_merged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let head = locals.take("head");
        let event = locals.take("event");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_busy:_tag",
                    Args::new([event.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_busy:_tag",
                    Args::new([head.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let tag = part_1;
        let head_tag = part_2;
        if !tag.is_none() && !head_tag.is_none() {
            world.set(&tag, "done", Val::Bool(true)).await?;
            world
                .call(
                    &world.get(&head_tag, "merged").await?,
                    "append",
                    Args::new([tag.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_busy_outcome`
fn note_busy_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let outcome = locals.take("outcome");
        let tag = call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_tag",
            Args::new([event.clone()]),
        )
        .await?;
        if tag.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_bind_home",
            Args::new([tag.clone()]),
        )
        .await?;
        if world
            .is_true(&world.get(&outcome, "steered").await?)
            .await?
            || world
                .is_true(&world.get(&outcome, "redirected").await?)
                .await?
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([
                    tag.clone(),
                    text("steered"),
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        } else if equal(
            world,
            &world.get(&outcome, "effective_mode").await?,
            &text("interrupt"),
        )
        .await?
        {
            world.set(&tag, "disposition", text("interrupted")).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_busy_admitting`
fn note_busy_admitting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let tag = call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_tag",
            Args::new([event.clone()]),
        )
        .await?;
        if !tag.is_none() {
            world.set(&tag, "admitting", Val::Bool(true)).await?;
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_bind_home",
                Args::new([tag.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_bind_home`
fn bind_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        world
            .set(
                &tag,
                "home",
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_busy_admitted`
fn note_busy_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let admission_id = locals.take("admission_id");
        let status = locals.take("status");
        let outcome = locals.take("outcome");
        let tag = call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_tag",
            Args::new([event.clone()]),
        )
        .await?;
        if tag.is_none() {
            return Ok(Val::None);
        }
        if equal(world, &status, &text("queued")).await? {
            world
                .set(
                    &tag,
                    "admission_id",
                    call(world, "builtins:str", Args::new([admission_id.clone()])).await?,
                )
                .await?;
            let new_1 = tag.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_busy:_queued")
                    .await?,
                &world.get(&tag, "admission_id").await?,
                new_1,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_queued")
                        .await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_busy:_QUEUED_MAX")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                let new_2 = Val::Bool(true);
                world
                    .set(
                        &item(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.observability.shared_metrics_busy:_queued",
                                        )
                                        .await?,
                                    "popitem",
                                    Args::default().with("last", Val::Bool(false)),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        "done",
                        new_2,
                    )
                    .await?;
            }
        } else if (contains(
            world,
            &Val::tuple([text("started"), text("unknown")]),
            &status,
        )
        .await?)
            || ((equal(world, &status, &text("terminal")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_REACHED_OUTCOMES")
                        .await?,
                    &outcome,
                )
                .await?))
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([
                    tag.clone(),
                    world.get(&tag, "disposition").await?,
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        } else if equal(world, &status, &text("terminal")).await? {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([tag.clone(), text("dropped"), Val::None]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:busy_row_settled`
fn busy_row_settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let admission_id = locals.take("admission_id");
        let outcome = locals.take("outcome");
        let tag = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_busy:_queued")
                    .await?,
                "pop",
                Args::new([
                    call(world, "builtins:str", Args::new([admission_id.clone()])).await?,
                    Val::None,
                ]),
            )
            .await?;
        if tag.is_none() || world.is_true(&world.get(&tag, "done").await?).await? {
            return Ok(Val::None);
        }
        if equal(world, &outcome, &text("steered")).await? {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([
                    tag.clone(),
                    text("steered"),
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        } else {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([tag.clone(), text("dropped"), Val::None]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_busy_parked`
fn note_busy_parked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let tag = call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_tag",
            Args::new([event.clone()]),
        )
        .await?;
        if !tag.is_none() {
            world.set(&tag, "parked", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:busy_turn_started`
fn busy_turn_started(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let admission_id = locals.take("admission_id");
        let tag = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_busy:_queued")
                    .await?,
                "pop",
                Args::new([
                    call(world, "builtins:str", Args::new([admission_id.clone()])).await?,
                    Val::None,
                ]),
            )
            .await?;
        if !tag.is_none() && !(world.is_true(&world.get(&tag, "done").await?).await?) {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([
                    tag.clone(),
                    world.get(&tag, "disposition").await?,
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:settle_busy_arrival`
fn settle_busy_arrival(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let discarded = locals.take("discarded");
        let tag = call(
            world,
            "hermes_cli.observability.shared_metrics_busy:_tag",
            Args::new([event.clone()]),
        )
        .await?;
        if tag.is_none()
            || (world.is_true(&world.get(&tag, "parked").await?).await?
                && !world.is_true(&discarded).await?)
        {
            return Ok(Val::None);
        }
        if !world.get(&tag, "admission_id").await?.is_none() {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_queued")
                        .await?,
                    "pop",
                    Args::new([world.get(&tag, "admission_id").await?, Val::None]),
                )
                .await?;
        }
        if !world.is_true(&discarded).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_busy:_cancelling",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            world.set(&tag, "done", Val::Bool(true)).await?;
        } else if world.is_true(&discarded).await?
            || world.is_true(&world.get(&tag, "admitting").await?).await?
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_resolve",
                Args::new([tag.clone(), text("dropped"), Val::None]),
            )
            .await?;
        } else {
            world.set(&tag, "done", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_cancelling`
fn cancelling(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut task = Val::None;
        let mut done_1 = block(async {
            task = call(world, "asyncio:current_task", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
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
            !task.is_none()
                && (ordered(
                    world,
                    &world.call(&task, "cancelling", Args::default()).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_resolve`
fn resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let disposition = locals.take("disposition");
        let reached = locals.take("reached");
        let rows = op(
            world,
            Op::Add,
            &list(vec![Val::tuple([tag.clone(), disposition.clone()])]),
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&tag, "merged").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let merged = thing_3;
                    all_1.push(Val::tuple([merged.clone(), text("merged")]));
                }
                all_1
            }),
        )
        .await?;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let arrival = part_6;
            let kind = part_7;
            world.set(&arrival, "done", Val::Bool(true)).await?;
            let seconds = if reached.is_none() {
                Val::None
            } else {
                op(
                    world,
                    Op::Sub,
                    &reached,
                    &world.get(&arrival, "arrived").await?,
                )
                .await?
            };
            let in_home = world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_in_home")
                .await?;
            let submit = world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_submit")
                .await?;
            world
                .call(
                    &submit,
                    "__call__",
                    Args::new([
                        in_home.clone(),
                        world.get(&tag, "home").await?,
                        world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_busy:_emit_busy_arrival",
                            )
                            .await?,
                        world.get(&arrival, "platform").await?,
                        kind.clone(),
                        seconds.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_emit_busy_arrival`
fn emit_busy_arrival(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let disposition = locals.take("disposition");
        let seconds = locals.take("seconds");
        let emit = world
            .look_up("hermes_cli.observability.shared_metrics_events:_emit")
            .await?;
        world
            .call(
                &emit,
                "__call__",
                Args::new([
                    world
                        .look_up("hermes_cli.observability.shared_metrics_busy:BUSY_ARRIVAL_METRIC")
                        .await?,
                    world
                        .look_up("hermes_cli.observability.shared_metrics_busy:busy_arrival_fields")
                        .await?,
                ])
                .with("platform", platform.clone())
                .with("disposition", disposition.clone())
                .with("seconds", seconds.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_day`
fn day(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let epoch = locals.take("epoch");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_busy:datetime",
                                    )
                                    .await?,
                                "fromtimestamp",
                                Args::new([epoch.clone()]).with(
                                    "tz",
                                    world
                                        .look_up("hermes_cli.observability.shared_metrics_busy:UTC")
                                        .await?,
                                ),
                            )
                            .await?,
                        "date",
                        Args::default(),
                    )
                    .await?,
                "isoformat",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_busy:_home_key`
fn home_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let raw = call(world, "builtins:str", Args::new([home.clone()])).await?;
        if !contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_busy:_resolved")
                .await?,
            &raw,
        )
        .await?
        {
            let mut done_1 = block(async {
                let new_2 = call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.observability.shared_metrics_busy:Path",
                                Args::new([raw.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_resolved")
                        .await?,
                    &raw,
                    new_2,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        let new_4 = raw.clone();
                        put_item(
                            world,
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_busy:_resolved")
                                .await?,
                            &raw,
                            new_4,
                        )
                        .await?;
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
        }
        item(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_busy:_resolved")
                .await?,
            &raw,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_busy:note_running_chat_owner`
fn note_running_chat_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let mut done_1 = block(async {
            let home = call(
                world,
                "hermes_cli.observability.shared_metrics_busy:_home_key",
                Args::new([world
                    .call(
                        &runner,
                        "_resolve_profile_home_for_source",
                        Args::new([source.clone()]),
                    )
                    .await?]),
            )
            .await?;
            let scope_2 = world
                .look_up("hermes_cli.observability.shared_metrics_busy:_peak_lock")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let new_4 = home.clone();
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_busy:_running")
                        .await?,
                    &call(world, "builtins:str", Args::new([session_key.clone()])).await?,
                    new_4,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_busy:logger")
                                .await?,
                            "debug",
                            Args::new([text("Running-chat owner not resolved")])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_busy:observe_running_chats`
fn observe_running_chats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_keys = locals.take("session_keys");
        let mut done_1 = block(async {
let keys = set(world, { let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &session_keys).await?;
while let Some(thing_4) = each_3.next(world).await? {
let key_2 = thing_4;
all_2.push(call(world, "builtins:str", Args::new([key_2.clone()])).await?);
}
all_2 }).await?;
let mut home = Val::None;
let scope_5 = world.look_up("hermes_cli.observability.shared_metrics_busy:_peak_lock").await?;
enter(world, &scope_5).await?;
let done_6 = block(async {
let mut key = Val::None;
let mut each_7 = Each::of(world, &list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics_busy:_running").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let k = thing_11;
if !(!contains(world, &keys, &k).await?) { continue; }
all_9.push(k.clone());
}
all_9 })).await?;
while let Some(thing_8) = each_7.next(world).await? {
key = thing_8;
remove_item(world, &world.look_up("hermes_cli.observability.shared_metrics_busy:_running").await?, &key).await?;
}
let mut get_hermes_home = Val::None;
let mut each_12 = Each::of(world, &op(world, Op::Sub, &keys, &call(world, "builtins:set", Args::new([world.look_up("hermes_cli.observability.shared_metrics_busy:_running").await?])).await?).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
key = thing_13;
if home.is_none() {
get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
home = call(world, "hermes_cli.observability.shared_metrics_busy:_home_key", Args::new([world.call(&get_hermes_home, "__call__", Args::default()).await?])).await?;
}
let new_14 = home.clone();
put_item(world, &world.look_up("hermes_cli.observability.shared_metrics_busy:_running").await?, &key, new_14).await?;
}
let counts = NewDict::default().done();
let mut owner = Val::None;
let mut each_15 = Each::of(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_busy:_running").await?, "values", Args::default()).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
owner = thing_16;
put_item(world, &counts, &owner, op(world, Op::Add, &world.call(&counts, "get", Args::new([owner.clone(), Val::Int(0)])).await?, &Val::Int(1)).await?).await?;
}
let today = call(world, "hermes_cli.observability.shared_metrics_busy:_day", Args::new([call(world, "hermes_cli.observability.shared_metrics_busy:_now", Args::default()).await?])).await?;
let mut stale = Val::None;
let mut each_17 = Each::of(world, &world.call(&counts, "items", Args::default()).await?).await?;
while let Some(thing_18) = each_17.next(world).await? {
let [part_19, part_20] = unpack(world, &thing_18).await?;
owner = part_19;
let count = part_20;
let days = world.call(&world.look_up("hermes_cli.observability.shared_metrics_busy:_peaks").await?, "setdefault", Args::new([owner.clone(), NewDict::default().done()])).await?;
put_item(world, &days, &today, call(world, "builtins:max", Args::new([world.call(&days, "get", Args::new([today.clone(), Val::Int(0)])).await?, count.clone()])).await?).await?;
let mut each_21 = Each::of(world, &item(world, &call(world, "builtins:sorted", Args::new([days.clone()])).await?, &slice(world, Val::None, negative(world, &world.look_up("hermes_cli.observability.shared_metrics_busy:_PEAK_DAYS").await?).await?, Val::None).await?).await?).await?;
while let Some(thing_22) = each_21.next(world).await? {
stale = thing_22;
remove_item(world, &days, &stale).await?;
}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_5, done_6).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_23) = &done_1 {
            let error_23 = error_23.clone();
            if takes(world, &error_23, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_busy:logger")
                                .await?,
                            "debug",
                            Args::new([text("Running-chat peak not updated")])
                                .with("exc_info", error_23.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_busy:wait_bucket",
        wait_bucket
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:busy_arrival_fields",
        busy_arrival_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_Arrival.__init__",
        arrival_init
    ),
    code!("hermes_cli.observability.shared_metrics_busy:_tag", tag),
    code!(
        "hermes_cli.observability.shared_metrics_busy:stamp_busy_arrival",
        stamp_busy_arrival
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_busy_merged",
        note_busy_merged
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_busy_outcome",
        note_busy_outcome
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_busy_admitting",
        note_busy_admitting
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_bind_home",
        bind_home
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_busy_admitted",
        note_busy_admitted
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:busy_row_settled",
        busy_row_settled
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_busy_parked",
        note_busy_parked
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:busy_turn_started",
        busy_turn_started
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:settle_busy_arrival",
        settle_busy_arrival
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_cancelling",
        cancelling
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_resolve",
        resolve
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_emit_busy_arrival",
        emit_busy_arrival
    ),
    code!("hermes_cli.observability.shared_metrics_busy:_day", day),
    code!(
        "hermes_cli.observability.shared_metrics_busy:_home_key",
        home_key
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:note_running_chat_owner",
        note_running_chat_owner
    ),
    code!(
        "hermes_cli.observability.shared_metrics_busy:observe_running_chats",
        observe_running_chats
    ),
];
