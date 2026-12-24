//! `gateway.session_ingress_burst` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ingress_burst:dispatch_busy_burst`
fn dispatch_busy_burst(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let merge_pending_message_event = world
            .look_up("gateway.platforms.base:merge_pending_message_event")
            .await?;
        let dispatch_shared_busy = world
            .look_up("gateway.session_ingress:dispatch_shared_busy")
            .await?;
        call(
            world,
            "gateway.session_ingress_burst:stamp_busy_arrival",
            Args::new([adapter.clone(), event.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "gateway.session_ingress_burst:_kind",
                    Args::new([adapter.clone(), event.clone()]),
                )
                .await?,
                call(
                    world,
                    "gateway.session_ingress_burst:_state",
                    Args::new([adapter.clone(), text("_shared_bursts")]),
                )
                .await?,
            ]),
        )
        .await?;
        let kind = part_1;
        let bursts = part_2;
        let mut burst = Val::None;
        while !{
            burst = world
                .call(&bursts, "get", Args::new([session_key.clone()]))
                .await?;
            burst.clone()
        }
        .is_none()
        {
            if !kind.is_none()
                && (equal(
                    world,
                    &kind,
                    &call(
                        world,
                        "gateway.session_ingress_burst:_kind",
                        Args::new([adapter.clone(), world.get(&burst, "head").await?]),
                    )
                    .await?,
                )
                .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &adapter,
                                "_can_merge_text_debounce_events",
                                Args::new([world.get(&burst, "head").await?, event.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &merge_pending_message_event,
                        "__call__",
                        Args::new([
                            {
                                let new_3 = NewDict::default();
                                new_3.put(session_key.clone(), world.get(&burst, "head").await?);
                                new_3.done()
                            },
                            session_key.clone(),
                            event.clone(),
                        ])
                        .with(
                            "merge_text",
                            Val::Bool(equal(world, &kind, &text("text")).await?),
                        ),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&burst, "absorbed").await?,
                        "append",
                        Args::new([event.clone()]),
                    )
                    .await?;
                call(
                    world,
                    "gateway.session_ingress_burst:note_busy_merged",
                    Args::new([world.get(&burst, "head").await?, event.clone()]),
                )
                .await?;
                world
                    .set(
                        &burst,
                        "last_ts",
                        call(world, "time:monotonic", Args::default()).await?,
                    )
                    .await?;
                call(
                    world,
                    "gateway.session_ingress_burst:_arm",
                    Args::new([adapter.clone(), session_key.clone(), burst.clone()]),
                )
                .await?;
                return world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress_burst:_accepted",
                            Args::new([adapter.clone(), burst.clone(), event.clone()]),
                        )
                        .await?,
                    )
                    .await;
            }
            call(
                world,
                "gateway.session_ingress_burst:_flush",
                Args::new([adapter.clone(), session_key.clone(), burst.clone()]),
            )
            .await?;
        }
        let previous = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress_burst:_state",
                    Args::new([adapter.clone(), text("_shared_burst_commits")]),
                )
                .await?,
                "get",
                Args::new([session_key.clone()]),
            )
            .await?;
        if !kind.is_none()
            && !previous.is_none()
            && !(world
                .is_true(&world.call(&previous, "done", Args::default()).await?)
                .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "gateway.session_ingress_burst:_serial",
                        Args::new([adapter.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .wait(
                    call(
                        world,
                        "asyncio:wait",
                        Args::new([set(world, vec![previous.clone()]).await?]),
                    )
                    .await?,
                )
                .await?;
            return world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress_burst:dispatch_busy_burst",
                        Args::new([adapter.clone(), event.clone(), session_key.clone()]),
                    )
                    .await?,
                )
                .await;
        }
        if kind.is_none() {
            if !previous.is_none() {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:wait",
                            Args::new([set(world, vec![previous.clone()]).await?]),
                        )
                        .await?,
                    )
                    .await?;
            }
            return world
                .wait(
                    world
                        .call(
                            &dispatch_shared_busy,
                            "__call__",
                            Args::new([adapter.clone(), event.clone(), session_key.clone()]),
                        )
                        .await?,
                )
                .await;
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let value_4 = call(
            world,
            "gateway.session_ingress_burst:_Burst",
            Args::new([
                event.clone(),
                world
                    .call(
                        &call(world, "asyncio:get_running_loop", Args::default()).await?,
                        "create_future",
                        Args::default(),
                    )
                    .await?,
                now.clone(),
                now.clone(),
            ]),
        )
        .await?;
        burst = value_4.clone();
        put_item(world, &bursts, &session_key, value_4.clone()).await?;
        call(
            world,
            "gateway.session_ingress_burst:_arm",
            Args::new([adapter.clone(), session_key.clone(), burst.clone()]),
        )
        .await?;
        world
            .wait(
                call(
                    world,
                    "gateway.session_ingress_burst:_accepted",
                    Args::new([adapter.clone(), burst.clone(), event.clone()]),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_ingress_burst:_accepted`
fn accepted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let burst = locals.take("burst");
        let event = locals.take("event");
        if world
            .is_true(
                &call(
                    world,
                    "gateway.session_ingress_burst:_serial",
                    Args::new([adapter.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:shield",
                    Args::new([world.get(&burst, "done").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &event,
                "_gateway_accepted",
                world.get(&burst, "head._gateway_accepted").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_burst:_arm`
fn arm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let session_key = locals.shared("session_key");
        let burst = locals.shared("burst");
        if !world.get(&burst.get(), "timer").await?.is_none() {
            world
                .call(
                    &world.get(&burst.get(), "timer").await?,
                    "cancel",
                    Args::default(),
                )
                .await?;
        }
        let delay = Shared::of(
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:min",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &world.get(&burst.get(), "last_ts").await?,
                                    &world
                                        .get(&adapter.get(), "_busy_text_debounce_seconds")
                                        .await?,
                                )
                                .await?,
                                op(
                                    world,
                                    Op::Add,
                                    &world.get(&burst.get(), "first_ts").await?,
                                    &world
                                        .get(&adapter.get(), "_busy_text_hard_cap_seconds")
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        &call(world, "time:monotonic", Args::default()).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        );
        let fire = world.closure(
            "gateway.session_ingress_burst:_arm.<locals>.fire",
            &["async"],
            arm_fire,
            vec![],
            &[
                ("adapter", &adapter),
                ("burst", &burst),
                ("delay", &delay),
                ("session_key", &session_key),
            ],
        );
        let new_1 = call(
            world,
            "gateway.session_ingress_burst:_track",
            Args::new([
                adapter.get(),
                call(
                    world,
                    "asyncio:create_task",
                    Args::new([world.call(&fire, "__call__", Args::default()).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        world.set(&burst.get(), "timer", new_1).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_burst:_arm.<locals>.fire`
fn arm_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let burst = locals.shared("burst");
        let delay = locals.shared("delay");
        let session_key = locals.shared("session_key");
        world
            .wait(call(world, "asyncio:sleep", Args::new([delay.get()])).await?)
            .await?;
        world
            .wait(
                call(
                    world,
                    "asyncio:shield",
                    Args::new([call(
                        world,
                        "gateway.session_ingress_burst:_flush",
                        Args::new([adapter.get(), session_key.get(), burst.get()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_burst:_flush`
fn flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let session_key = locals.shared("session_key");
        let burst = locals.take("burst");
        if world.get(&burst, "commit").await?.is_none() {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "gateway.session_ingress_burst:_state",
                        Args::new([adapter.clone(), text("_shared_bursts")]),
                    )
                    .await?,
                    call(
                        world,
                        "gateway.session_ingress_burst:_state",
                        Args::new([adapter.clone(), text("_shared_burst_commits")]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let bursts = part_1;
            let tails = Shared::of(part_2);
            if is_same(
                &world
                    .call(&bursts, "get", Args::new([session_key.get()]))
                    .await?,
                &burst,
            ) {
                remove_item(world, &bursts, &session_key.get()).await?;
            }
            if !is_same(
                &world.get(&burst, "timer").await?,
                &call(world, "asyncio:current_task", Args::default()).await?,
            ) {
                world
                    .call(
                        &world.get(&burst, "timer").await?,
                        "cancel",
                        Args::default(),
                    )
                    .await?;
            }
            let value_3 = call(
                world,
                "gateway.session_ingress_burst:_track",
                Args::new([
                    adapter.clone(),
                    call(
                        world,
                        "asyncio:create_task",
                        Args::new([call(
                            world,
                            "gateway.session_ingress_burst:_commit",
                            Args::new([
                                adapter.clone(),
                                session_key.get(),
                                burst.clone(),
                                world
                                    .call(&tails.get(), "get", Args::new([session_key.get()]))
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            world.set(&burst, "commit", value_3.clone()).await?;
            let new_4 = value_3.clone();
            put_item(world, &tails.get(), &session_key.get(), new_4).await?;
            world
                .call(
                    &world.get(&burst, "commit").await?,
                    "add_done_callback",
                    Args::new([world.closure(
                        "gateway.session_ingress_burst:_flush.<locals>.<lambda>",
                        &[],
                        flush_lambda,
                        vec![Param {
                            name: "task",
                            kind: "",
                            default: None,
                        }],
                        &[("session_key", &session_key), ("tails", &tails)],
                    )]),
                )
                .await?;
            world
                .call(
                    &world.get(&burst, "commit").await?,
                    "add_done_callback",
                    Args::new([call(
                        world,
                        "gateway.session_ingress_burst:partial",
                        Args::new([
                            world
                                .look_up("gateway.session_ingress_burst:_settle")
                                .await?,
                            burst.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        world.get(&burst, "commit").await
    })
}

/// `gateway.session_ingress_burst:_flush.<locals>.<lambda>`
fn flush_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let session_key = locals.shared("session_key");
        let tails = locals.shared("tails");
        Ok({
            let first_1 = Val::Bool(is_same(
                &world
                    .call(&tails.get(), "get", Args::new([session_key.get()]))
                    .await?,
                &task,
            ));
            if world.is_true(&first_1).await? {
                world
                    .call(&tails.get(), "pop", Args::new([session_key.get()]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `gateway.session_ingress_burst:when_returned_inputs_durable`
fn when_returned_inputs_durable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let persist = locals.take("persist");
        if !call(
            world,
            "builtins:getattr",
            Args::new([adapter.get(), text("_durable_persist"), Val::None]),
        )
        .await?
        .is_none()
        {
            let new_1 = persist.clone();
            world.set(&adapter.get(), "_durable_persist", new_1).await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_ingress_burst:_undurable",
                    Args::new([adapter.get()]),
                )
                .await?,
            )
            .await?)
        {
            world
                .wait(world.call(&persist, "__call__", Args::default()).await?)
                .await?;
            return Ok(Val::None);
        }
        let new_2 = persist.clone();
        world.set(&adapter.get(), "_durable_persist", new_2).await?;
        let later = world.closure(
            "gateway.session_ingress_burst:when_returned_inputs_durable.<locals>.later",
            &["async"],
            when_returned_inputs_durable_later,
            vec![],
            &[("adapter", &adapter)],
        );
        call(
            world,
            "gateway.session_ingress_burst:_track",
            Args::new([
                adapter.get(),
                call(
                    world,
                    "asyncio:create_task",
                    Args::new([world.call(&later, "__call__", Args::default()).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_burst:when_returned_inputs_durable.<locals>.later`
fn when_returned_inputs_durable_later(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let mut latest = Val::None;
        let done_1 = block(async {
            let mut pending = Val::None;
            while world
                .is_true(&{
                    pending = call(
                        world,
                        "gateway.session_ingress_burst:_undurable",
                        Args::new([adapter.get()]),
                    )
                    .await?;
                    pending.clone()
                })
                .await?
            {
                world
                    .wait(call(world, "asyncio:wait", Args::new([pending.clone()])).await?)
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            latest = world
                .call(
                    &world.get(&adapter.get(), "__dict__").await?,
                    "pop",
                    Args::new([text("_durable_persist"), Val::None]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .wait(world.call(&latest, "__call__", Args::default()).await?)
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_burst:fence_held_burst`
fn fence_held_burst(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let session_key = locals.take("session_key");
        let epoch = locals.take("epoch");
        let burst = world
            .call(
                &world
                    .call(
                        &world.get(&adapter, "__dict__").await?,
                        "get",
                        Args::new([text("_shared_bursts"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([session_key.clone()]),
            )
            .await?;
        if !burst.is_none() {
            let new_1 = epoch.clone();
            world
                .set(
                    &world.get(&burst, "head").await?,
                    "_burst_stop_epoch",
                    new_1,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_ingress_burst:dispatch_busy_burst",
        dispatch_busy_burst
    ),
    code!("gateway.session_ingress_burst:_accepted", accepted),
    code!("gateway.session_ingress_burst:_arm", arm),
    code!("gateway.session_ingress_burst:_flush", flush),
    code!(
        "gateway.session_ingress_burst:when_returned_inputs_durable",
        when_returned_inputs_durable
    ),
    code!(
        "gateway.session_ingress_burst:fence_held_burst",
        fence_held_burst
    ),
];
