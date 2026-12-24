//! `gateway.session_producer_lifecycle` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_producer_lifecycle:_turns`
fn turns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let mut turns = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("producer_turns"), Val::None]),
        )
        .await?;
        if turns.is_none() {
            let value_1 = NewDict::default().done();
            turns = value_1.clone();
            world
                .set(&authority, "producer_turns", value_1.clone())
                .await?;
        }
        Ok(turns.clone())
    })
}

/// `gateway.session_producer_lifecycle:mark_producer_admission`
fn mark_producer_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let event = locals.take("event");
        let row = locals.take("row");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("_producer_delivery"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
            && (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("queued"),
            )
            .await?)
        {
            world
                .call(
                    &call(
                        world,
                        "gateway.session_producer_lifecycle:_turns",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                    "setdefault",
                    Args::new([item(world, &row, &text("admission_id")).await?, Val::None]),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), text("_busy_observed"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "gateway.session_producer_lifecycle:_observed",
                            Args::new([authority.clone()]),
                        )
                        .await?,
                        "add",
                        Args::new([item(world, &row, &text("admission_id")).await?]),
                    )
                    .await?;
                world
                    .set(
                        &event,
                        "_observed_turn",
                        Val::tuple([
                            authority.clone(),
                            item(world, &row, &text("admission_id")).await?,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:_observed`
fn observed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let mut observed = call(
            world,
            "builtins:getattr",
            Args::new([
                authority.clone(),
                text("observed_producer_turns"),
                Val::None,
            ]),
        )
        .await?;
        if observed.is_none() {
            let value_1 = call(world, "builtins:set", Args::default()).await?;
            observed = value_1.clone();
            world
                .set(&authority, "observed_producer_turns", value_1.clone())
                .await?;
        }
        Ok(observed.clone())
    })
}

/// `gateway.session_producer_lifecycle:_Bracket.__init__`
fn bracket_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let adapter = locals.take("adapter");
        let event = locals.take("event");
        let hooks = locals.take("hooks");
        let reply_anchor_for_event = world
            .look_up("gateway.platforms.base:_reply_anchor_for_event")
            .await?;
        let thread_metadata_for_event = world
            .look_up("gateway.platforms.base:_thread_metadata_for_event")
            .await?;
        let typing_metadata_for_turn = world
            .look_up("gateway.platforms.helpers:typing_metadata_for_turn")
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([adapter.clone(), event.clone(), hooks.clone()]),
        )
        .await?;
        world.set(&this, "adapter", part_1).await?;
        world.set(&this, "event", part_2).await?;
        world.set(&this, "hooks", part_3).await?;
        world
            .set(
                &this,
                "metadata",
                world
                    .call(
                        &typing_metadata_for_turn,
                        "__call__",
                        Args::new([
                            adapter.clone(),
                            world.get(&event, "source.chat_id").await?,
                            world
                                .call(
                                    &reply_anchor_for_event,
                                    "__call__",
                                    Args::new([event.clone()]),
                                )
                                .await?,
                            world
                                .call(
                                    &thread_metadata_for_event,
                                    "__call__",
                                    Args::new([event.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "stop",
                call(world, "asyncio:Event", Args::default()).await?,
            )
            .await?;
        world.set(&this, "typing", Val::None).await?;
        world.set(&this, "closed", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:_Bracket.stop_typing`
fn bracket_stop_typing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([world.get(&this, "typing").await?, Val::None]),
        )
        .await?;
        let task = part_1;
        world.set(&this, "typing", part_2).await?;
        if !task.is_none() {
            world
                .call(&world.get(&this, "stop").await?, "set", Args::default())
                .await?;
            world
                .wait(
                    world
                        .call(
                            &world.get(&this, "adapter").await?,
                            "_stop_typing_refresh",
                            Args::new([
                                world.get(&this, "event.source.chat_id").await?,
                                task.clone(),
                            ])
                            .with("metadata", world.get(&this, "metadata").await?),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:_Bracket.close`
fn bracket_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let outcome = locals.take("outcome");
        if world.is_true(&world.get(&this, "closed").await?).await? {
            return Ok(Val::None);
        }
        world.set(&this, "closed", Val::Bool(true)).await?;
        world
            .wait(world.call(&this, "stop_typing", Args::default()).await?)
            .await?;
        if world.is_true(&world.get(&this, "hooks").await?).await? {
            world
                .wait(
                    world
                        .call(
                            &world.get(&this, "adapter").await?,
                            "_run_processing_hook",
                            Args::new([
                                text("on_processing_complete"),
                                world.get(&this, "event").await?,
                                outcome.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:_open`
fn open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let row = locals.take("row");
        let event = locals.take("event");
        let turns = call(
            world,
            "gateway.session_producer_lifecycle:_turns",
            Args::new([authority.clone()]),
        )
        .await?;
        if !contains(
            world,
            &turns,
            &item(world, &row, &text("admission_id")).await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let baseplatformadapter = world
            .look_up("gateway.platforms.base:BasePlatformAdapter")
            .await?;
        let prefetched_delivery_scopes = world
            .look_up("gateway.profile_scope_prefetch:prefetched_delivery_scopes")
            .await?;
        let followup_processing_hooks_apply = world
            .look_up("gateway.run_turn_followup_ack:_followup_processing_hooks_apply")
            .await?;
        let adapter = world
            .call(
                &world.get(&authority, "runner").await?,
                "_adapter_for_source",
                Args::new([world.get(&event, "source").await?]),
            )
            .await?;
        let typing = Val::Bool(
            !adapter.is_none()
                && (!is_same(
                    &world
                        .get(
                            &call(world, "builtins:type", Args::new([adapter.clone()])).await?,
                            "send_typing",
                        )
                        .await?,
                    &world.get(&baseplatformadapter, "send_typing").await?,
                )),
        );
        let hooks = world
            .call(
                &followup_processing_hooks_apply,
                "__call__",
                Args::new([adapter.clone(), event.clone()]),
            )
            .await?;
        if !(world.is_true(&typing).await? || world.is_true(&hooks).await?) {
            world
                .call(
                    &turns,
                    "pop",
                    Args::new([item(world, &row, &text("admission_id")).await?, Val::None]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut bracket = Val::None;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &prefetched_delivery_scopes,
                    "__call__",
                    Args::new([adapter.clone(), event.clone()]),
                )
                .await?;
            enter_async(world, &scope_2).await?;
            let done_3 = block(async {
                let value_4 = call(
                    world,
                    "gateway.session_producer_lifecycle:_Bracket",
                    Args::new([adapter.clone(), event.clone(), hooks.clone()]),
                )
                .await?;
                bracket = value_4.clone();
                let new_5 = value_4.clone();
                put_item(
                    world,
                    &turns,
                    &item(world, &row, &text("admission_id")).await?,
                    new_5,
                )
                .await?;
                if world.is_true(&typing).await? {
                    world
                        .set(
                            &bracket,
                            "typing",
                            world
                                .call(
                                    &adapter,
                                    "_start_typing_refresh",
                                    Args::new([
                                        event.clone(),
                                        world.get(&bracket, "stop").await?,
                                        world.get(&bracket, "metadata").await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                }
                if world.is_true(&hooks).await? {
                    world
                        .wait(
                            world
                                .call(
                                    &adapter,
                                    "_run_processing_hook",
                                    Args::new([text("on_processing_start"), event.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave_async(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    if !bracket.is_none() {
                        world
                            .call(&world.get(&bracket, "stop").await?, "set", Args::default())
                            .await?;
                        if !world.get(&bracket, "typing").await?.is_none() {
                            world
                                .call(
                                    &world.get(&bracket, "typing").await?,
                                    "cancel",
                                    Args::default(),
                                )
                                .await?;
                        }
                    }
                    world
                        .call(
                            &turns,
                            "pop",
                            Args::new([item(world, &row, &text("admission_id")).await?, Val::None]),
                        )
                        .await?;
                    return Err(error_6.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(bracket.clone())
    })
}

/// `gateway.session_producer_lifecycle:close_producer_turn`
fn close_producer_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let outcome = locals.take("outcome");
        let bracket = world
            .call(
                &call(
                    world,
                    "gateway.session_producer_lifecycle:_turns",
                    Args::new([authority.clone()]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if !bracket.is_none() {
            world
                .wait(
                    world
                        .call(&bracket, "close", Args::new([outcome.clone()]))
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:close_settled_turn`
fn close_settled_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        if !contains(
            world,
            &call(
                world,
                "gateway.session_producer_lifecycle:_observed",
                Args::new([authority.clone()]),
            )
            .await?,
            &admission_id,
        )
        .await?
        {
            world
                .wait(
                    call(
                        world,
                        "gateway.session_producer_lifecycle:close_producer_turn",
                        Args::new([
                            authority.clone(),
                            admission_id.clone(),
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "gateway.session_producer_lifecycle:ProcessingOutcome",
                                        )
                                        .await?,
                                    "SUCCESS",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:close_observed_turn`
fn close_observed_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let delivered = locals.take("delivered");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    event.clone(),
                    text("_observed_turn"),
                    Val::tuple([Val::None, Val::None]),
                ]),
            )
            .await?,
        )
        .await?;
        let authority = part_1;
        let admission_id = part_2;
        if authority.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &call(
                    world,
                    "gateway.session_producer_lifecycle:_observed",
                    Args::new([authority.clone()]),
                )
                .await?,
                "discard",
                Args::new([admission_id.clone()]),
            )
            .await?;
        if world
            .call(
                &call(
                    world,
                    "gateway.session_producer_lifecycle:_turns",
                    Args::new([authority.clone()]),
                )
                .await?,
                "get",
                Args::new([admission_id.clone()]),
            )
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        world
            .wait(
                call(
                    world,
                    "gateway.session_producer_lifecycle:close_producer_turn",
                    Args::new([
                        authority.clone(),
                        admission_id.clone(),
                        if world.is_true(&delivered).await? {
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "gateway.session_producer_lifecycle:ProcessingOutcome",
                                        )
                                        .await?,
                                    "SUCCESS",
                                )
                                .await?
                        } else {
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "gateway.session_producer_lifecycle:ProcessingOutcome",
                                        )
                                        .await?,
                                    "FAILURE",
                                )
                                .await?
                        },
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_producer_lifecycle:drop_producer_turn`
fn drop_producer_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let bracket = world
            .call(
                &call(
                    world,
                    "gateway.session_producer_lifecycle:_turns",
                    Args::new([authority.clone()]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if bracket.is_none() || world.is_true(&world.get(&bracket, "closed").await?).await? {
            return Ok(Val::None);
        }
        let task = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "create_task",
                Args::new([world
                    .call(
                        &bracket,
                        "close",
                        Args::new([world
                            .get(
                                &world
                                    .look_up("gateway.session_producer_lifecycle:ProcessingOutcome")
                                    .await?,
                                "FAILURE",
                            )
                            .await?]),
                    )
                    .await?]),
            )
            .await?;
        world
            .call(
                &world.get(&bracket, "adapter._background_tasks").await?,
                "add",
                Args::new([task.clone()]),
            )
            .await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world
                    .get(&bracket, "adapter._background_tasks.discard")
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_producer_lifecycle:_turns", turns),
    code!(
        "gateway.session_producer_lifecycle:mark_producer_admission",
        mark_producer_admission
    ),
    code!("gateway.session_producer_lifecycle:_observed", observed),
    code!(
        "gateway.session_producer_lifecycle:_Bracket.__init__",
        bracket_init
    ),
    code!(
        "gateway.session_producer_lifecycle:_Bracket.stop_typing",
        bracket_stop_typing
    ),
    code!(
        "gateway.session_producer_lifecycle:_Bracket.close",
        bracket_close
    ),
    code!("gateway.session_producer_lifecycle:_open", open),
    code!(
        "gateway.session_producer_lifecycle:close_producer_turn",
        close_producer_turn
    ),
    code!(
        "gateway.session_producer_lifecycle:close_settled_turn",
        close_settled_turn
    ),
    code!(
        "gateway.session_producer_lifecycle:close_observed_turn",
        close_observed_turn
    ),
    code!(
        "gateway.session_producer_lifecycle:drop_producer_turn",
        drop_producer_turn
    ),
];
