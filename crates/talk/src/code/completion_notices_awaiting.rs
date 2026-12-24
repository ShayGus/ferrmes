//! `agent.completion_notices.awaiting` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.completion_notices.awaiting:_adjust`
fn adjust(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owners = locals.take("owners");
        let delta = locals.take("delta");
        let scope_1 = world
            .look_up("agent.completion_notices.awaiting:_in_flight_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(world, &owners).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let owner = thing_4;
                if !world.is_true(&owner).await? {
                    continue;
                }
                let own_5 = world
                    .look_up("agent.completion_notices.awaiting:_in_flight")
                    .await?;
                let index_6 = owner.clone();
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_5, &index_6).await?,
                    &delta,
                )
                .await?;
                put_item(world, &own_5, &index_6, new).await?;
                if ordered(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("agent.completion_notices.awaiting:_in_flight")
                            .await?,
                        &owner,
                    )
                    .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    remove_item(
                        world,
                        &world
                            .look_up("agent.completion_notices.awaiting:_in_flight")
                            .await?,
                        &owner,
                    )
                    .await?;
                }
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

/// `agent.completion_notices.awaiting:drained_for`
fn drained_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry = locals.take("registry");
        let owns = locals.take("owns");
        world
            .call(&registry, "restore_completions", Args::default())
            .await?;
        let ready = call(
            world,
            "agent.completion_notices.awaiting:take_ready",
            Args::new([world.get(&registry, "completion_queue").await?, Val::Int(0)]),
        )
        .await?;
        let done_1 = block(async {
            let mine = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &ready).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let evt_2 = thing_4;
                    if !(world
                        .is_true(
                            &world
                                .call(&owns, "__call__", Args::new([evt_2.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(evt_2.clone());
                }
                all_2
            });
            let mut each_5 = Each::of(world, &ready).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let evt = thing_6;
                if !({
                    let mut found_7 = false;
                    let mut each_9 = Each::of(world, &mine).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let m = thing_10;
                        if (is_same(&evt, &m)) {
                            found_7 = true;
                            break 'search_8;
                        }
                    }
                    found_7
                }) {
                    world
                        .call(
                            &world.get(&registry, "completion_queue").await?,
                            "put",
                            Args::new([evt.clone()]),
                        )
                        .await?;
                }
            }
            locals.give(mine.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_11 = block(async {
            call(
                world,
                "agent.completion_notices.awaiting:release",
                Args::new([ready.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_11 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.completion_notices.awaiting:retained_for_delivery`
fn retained_for_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([s.clone(), text("_finish_claimed"), Val::Bool(false)]),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&s, "_completion_event").await?,
                                    "is_set",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `agent.completion_notices.awaiting:awaits_notification`
fn awaits_notification(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry = locals.take("registry");
        let owner_task_ids = locals.take("owner_task_ids");
        let owners = Shared::of(
            set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &owner_task_ids).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let o = thing_3;
                    if !world.is_true(&o).await? {
                        continue;
                    }
                    all_1.push(o.clone());
                }
                all_1
            })
            .await?,
        );
        if !world.is_true(&owners.get()).await? {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&world.call(&registry, "_any_running", Args::new([world.closure("agent.completion_notices.awaiting:awaits_notification.<locals>.<lambda>", &[], awaits_notification_lambda, vec![Param { name: "s", kind: "", default: None }], &[("owners", &owners)])])).await?).await? {
return Ok(Val::Bool(true));
}
        let scope_4 = world.get(&registry, "_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if {
                let mut found_6 = false;
                let mut each_8 = Each::of(
                    world,
                    &Val::tuple([
                        world.get(&registry, "_running").await?,
                        world.get(&registry, "_finished").await?,
                    ]),
                )
                .await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let store = thing_9;
                    let mut each_10 =
                        Each::of(world, &world.call(&store, "values", Args::default()).await?)
                            .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let s = thing_11;
                        if ((contains(
                            world,
                            &owners.get(),
                            &world.get(&s, "owner_task_id").await?,
                        )
                        .await?)
                            && world
                                .is_true(&world.get(&s, "notify_on_complete").await?)
                                .await?
                            && world.is_true(&world.get(&s, "exited").await?).await?
                            && !(world
                                .is_true(
                                    &world
                                        .call(
                                            &world.get(&s, "_completion_event").await?,
                                            "is_set",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?))
                        {
                            found_6 = true;
                            break 'search_7;
                        }
                    }
                }
                found_6
            } {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let queue = world.get(&registry, "completion_queue").await?;
        let scope_12 = world.get(&queue, "mutex").await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            let scope_14 = world
                .look_up("agent.completion_notices.awaiting:_in_flight_lock")
                .await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                if {
                    let mut found_16 = false;
                    let mut each_18 = Each::of(world, &owners.get()).await?;
                    'search_17: while let Some(thing_19) = each_18.next(world).await? {
                        let o = thing_19;
                        if (world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .look_up("agent.completion_notices.awaiting:_in_flight")
                                            .await?,
                                        "get",
                                        Args::new([o.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_16 = true;
                            break 'search_17;
                        }
                    }
                    found_16
                } {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_14, done_15).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::Bool({
                let mut found_20 = false;
                let mut each_22 = Each::of(world, &world.get(&queue, "queue").await?).await?;
                'search_21: while let Some(thing_23) = each_22.next(world).await? {
                    let evt = thing_23;
                    if (contains(
                        world,
                        &owners.get(),
                        &call(
                            world,
                            "agent.completion_notices.awaiting:_owner",
                            Args::new([evt.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                    {
                        found_20 = true;
                        break 'search_21;
                    }
                }
                found_20
            })));
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.completion_notices.awaiting:awaits_notification.<locals>.<lambda>`
fn awaits_notification_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let owners = locals.shared("owners");
        Ok({
            let first_1 = Val::Bool(
                contains(world, &owners.get(), &world.get(&s, "owner_task_id").await?).await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "agent.completion_notices.awaiting:_notifies",
                    Args::new([s.clone()]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.completion_notices.awaiting:_adjust", adjust),
    code!("agent.completion_notices.awaiting:drained_for", drained_for),
    code!(
        "agent.completion_notices.awaiting:retained_for_delivery",
        retained_for_delivery
    ),
    code!(
        "agent.completion_notices.awaiting:awaits_notification",
        awaits_notification
    ),
];
