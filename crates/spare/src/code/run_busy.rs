//! `gateway.run_busy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.run_busy:GatewayBusySessionMixin._enqueue_fifo`
fn gateway_busy_session_mixin_enqueue_fifo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let queued_event = locals.take("queued_event");
        let adapter = locals.take("adapter");
        let pending_slot = if !adapter.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([adapter.clone(), text("_pending_messages"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if pending_slot.is_none() {
            return Ok(Val::None);
        }
        if contains(world, &pending_slot, &session_key).await? {
            world
                .call(
                    &world
                        .get(
                            &world
                                .call(&this, "_session_state", Args::new([session_key.clone()]))
                                .await?,
                            "conversation.queued_events",
                        )
                        .await?,
                    "append",
                    Args::new([queued_event.clone()]),
                )
                .await?;
        } else {
            put_item(world, &pending_slot, &session_key, queued_event.clone()).await?;
        }
        world
            .set(&queued_event, "_gateway_accepted", Val::Bool(true))
            .await?;
        world
            .set(&queued_event, "_mute_exempt", Val::Bool(true))
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._promote_queued_event`
fn gateway_busy_session_mixin_promote_queued_event(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let adapter = locals.take("adapter");
        let pending_event = locals.take("pending_event");
        let overflow = world
            .call(&this, "_overflow_queue", Args::new([session_key.clone()]))
            .await?;
        if !world.is_true(&overflow).await? {
            return Ok(pending_event.clone());
        }
        if pending_event.is_none() {
            return world.call(&overflow, "pop", Args::new([Val::Int(0)])).await;
        }
        if !adapter.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([adapter.clone(), text("_pending_messages")]),
                    )
                    .await?,
                )
                .await?
        {
            let new_1 = world
                .call(&overflow, "pop", Args::new([Val::Int(0)]))
                .await?;
            put_item(
                world,
                &world.get(&adapter, "_pending_messages").await?,
                &session_key,
                new_1,
            )
            .await?;
        }
        Ok(pending_event.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._requeue_event_at_front`
fn gateway_busy_session_mixin_requeue_event_at_front(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let event = locals.take("event");
        let adapter = locals.take("adapter");
        let pending_slot = if !adapter.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([adapter.clone(), text("_pending_messages"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if pending_slot.is_none() {
            return Ok(Val::None);
        }
        let staged = world
            .call(&pending_slot, "get", Args::new([session_key.clone()]))
            .await?;
        if !staged.is_none() {
            world
                .call(
                    &world
                        .get(
                            &world
                                .call(&this, "_session_state", Args::new([session_key.clone()]))
                                .await?,
                            "conversation.queued_events",
                        )
                        .await?,
                    "insert",
                    Args::new([Val::Int(0), staged.clone()]),
                )
                .await?;
        }
        put_item(world, &pending_slot, &session_key, event.clone()).await?;
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._defer_past_exhaustion_reset`
fn gateway_busy_session_mixin_defer_past_exhaustion_reset(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = locals.take("result");
        let adapter = locals.take("adapter");
        let source = locals.take("source");
        let session_key = locals.take("session_key");
        let mut pending_event = locals.take("pending_event");
        let leftover_steer = world
            .call(
                &{
                    let first_1 = world
                        .call(&result, "get", Args::new([text("pending_steer")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if pending_event.is_none() && !world.is_true(&leftover_steer).await? {
            return Ok(Val::Bool(false));
        }
        if pending_event.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_adapter_drains_after_turn",
                            Args::new([session_key.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &this,
                    "_return_steer_on_receipt",
                    Args::new([session_key.clone(), leftover_steer.clone()]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if world.is_true(&leftover_steer).await? {
            if !pending_event.is_none() {
                world
                    .call(
                        &world
                            .get(
                                &world
                                    .call(&this, "_session_state", Args::new([session_key.clone()]))
                                    .await?,
                                "conversation.queued_events",
                            )
                            .await?,
                        "insert",
                        Args::new([Val::Int(0), pending_event.clone()]),
                    )
                    .await?;
            }
            pending_event = world
                .call(
                    &this,
                    "_carry_over_event",
                    Args::new([session_key.clone(), source.clone(), leftover_steer.clone()]),
                )
                .await?;
        }
        let new_2 = pending_event.clone();
        put_item(
            world,
            &world.get(&adapter, "_pending_messages").await?,
            &session_key,
            new_2,
        )
        .await?;
        world.call(&world.look_up("gateway.run_busy:logger").await?, "info", Args::new([text("Deferring queued follow-up for session %s until after its compression-exhausted reset"), session_key.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._take_steer_before_eviction`
fn gateway_busy_session_mixin_take_steer_before_eviction(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let event = locals.take("event");
        let executing_admission = world
            .look_up("gateway.session_ingress:executing_admission")
            .await?;
        let execution_result = world
            .look_up("gateway.session_results:execution_result")
            .await?;
        let adapter = if !source.is_none() {
            world
                .call(&this, "_delivery_adapter_for", Args::new([source.clone()]))
                .await?
        } else {
            Val::None
        };
        let drains = {
            let first_2 = Val::Bool(
                world
                    .is_instance(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([adapter.clone(), text("_pending_messages"), Val::None]),
                        )
                        .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(&executing_admission, "get", Args::default())
                                    .await?,
                            )
                            .await?),
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                event.clone(),
                                text("_adapter_drains_after"),
                                Val::Bool(false),
                            ]),
                        )
                        .await?
                    }
                }
            } else {
                first_2
            }
        };
        let captured = if world
            .is_true(
                &world
                    .call(&executing_admission, "get", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&execution_result, "get", Args::default())
                .await?
        } else {
            Val::None
        };
        let result = if world
            .is_instance(&captured, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&captured, "get", Args::new([text("result")]))
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&drains).await?
            && !(world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let first_agent = world
            .look_up("gateway.run_agent_cache:_first_agent")
            .await?;
        let lock = {
            let first_3 = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_agent_cache_lock"), Val::None]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(world, "contextlib:nullcontext", Args::default()).await?
            }
        };
        let mut agent = Val::None;
        let scope_4 = lock.clone();
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            agent = world
                .call(
                    &first_agent,
                    "__call__",
                    Args::new([world
                        .call(
                            &{
                                let first_6 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([this.clone(), text("_agent_cache"), Val::None]),
                                )
                                .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([session_key.clone()]),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let drain = {
            let first_7 = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("_drain_leftover_steer"), Val::None]),
            )
            .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_drain_pending_steer"), Val::None]),
                )
                .await?
            }
        };
        let mut text_ = if world
            .is_true(&call(world, "builtins:callable", Args::new([drain.clone()])).await?)
            .await?
        {
            world.call(&drain, "__call__", Args::default()).await?
        } else {
            Val::None
        };
        text_ = if world
            .is_instance(&text_, &world.name("builtins:str")?)
            .await?
        {
            {
                let first_8 = world.call(&text_, "strip", Args::default()).await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    Val::None
                }
            }
        } else {
            Val::None
        };
        if world.is_true(&text_).await? && !world.is_true(&drains).await? {
            world
                .call(
                    &this,
                    "_return_steer_on_receipt",
                    Args::new([session_key.clone(), text_.clone()])
                        .with("newly_drained", Val::Bool(true)),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok(text_.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._return_steer_on_receipt`
fn gateway_busy_session_mixin_return_steer_on_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        let text_ = locals.take("text");
        let newly_drained = locals.take("newly_drained");
        let execution_result = world
            .look_up("gateway.session_results:execution_result")
            .await?;
        let captured = world
            .call(&execution_result, "get", Args::default())
            .await?;
        let result = if world
            .is_instance(&captured, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&captured, "get", Args::new([text("result")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let prior = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&result, "get", Args::new([text("pending_steer")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&newly_drained).await?
            && (contains(
                world,
                &{
                    let mut shown_3 = String::new();
                    shown_3.push_str("\n");
                    shown_3 += &shown(world, &prior, ' ', "").await?;
                    shown_3.push_str("\n");
                    Val::from(shown_3)
                },
                &{
                    let mut shown_2 = String::new();
                    shown_2.push_str("\n");
                    shown_2 += &shown(world, &text_, ' ', "").await?;
                    shown_2.push_str("\n");
                    Val::from(shown_2)
                },
            )
            .await?)
        {
            return Ok(Val::None);
        }
        put_item(
            world,
            &result,
            &text("pending_steer"),
            if world.is_true(&prior).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &prior, ' ', "").await?;
                    shown_4.push_str("\n");
                    shown_4 += &shown(world, &text_, ' ', "").await?;
                    Val::from(shown_4)
                }
            } else {
                text_.clone()
            },
        )
        .await?;
        world
            .call(
                &world.look_up("gateway.run_busy:logger").await?,
                "info",
                Args::new([
                    text("Returned a /steer of session %s on its turn result"),
                    session_key.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._discard_pending_command`
fn gateway_busy_session_mixin_discard_pending_command(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let pending_event = locals.take("pending_event");
        let pending = locals.take("pending");
        if !(world.is_true(&pending).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.call(&pending, "strip", Args::default()).await?,
                            "startswith",
                            Args::new([text("/")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([pending_event.clone(), pending.clone()]));
        }
        if !pending_event.is_none()
            && !(world
                .is_true(&world.get(&pending_event, "allow_gateway_control").await?)
                .await?)
        {
            return Ok(Val::tuple([pending_event.clone(), pending.clone()]));
        }
        let leftover_steer = if world.is_true(&result).await? {
            world
                .call(
                    &{
                        let first_1 = world
                            .call(&result, "get", Args::new([text("pending_steer")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if pending_event.is_none()
            && world.is_true(&leftover_steer).await?
            && (equal(world, &pending, &leftover_steer).await?)
        {
            return Ok(Val::tuple([pending_event.clone(), pending.clone()]));
        }
        let pending_cmd_word = world
            .call(
                &item(
                    world,
                    &item(
                        world,
                        &world
                            .call(
                                &world.call(&pending, "strip", Args::default()).await?,
                                "split",
                                Args::new([Val::None, Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&pending_cmd_word).await? {
            let scope_2 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
let rc_pending = world.look_up("hermes_cli.commands:resolve_command").await?;
if world.is_true(&world.call(&rc_pending, "__call__", Args::new([pending_cmd_word.clone()])).await?).await? {
world.call(&world.look_up("gateway.run_busy:logger").await?, "info", Args::new([text("Discarding command '/%s' from pending queue — commands must not be passed as agent input"), pending_cmd_word.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::None, Val::None])));
}
Ok(Flow::Next)
}).await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::tuple([pending_event.clone(), pending.clone()]))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._merge_leftover_steer`
fn gateway_busy_session_mixin_merge_leftover_steer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = locals.take("result");
        let adapter = locals.take("adapter");
        let source = locals.take("source");
        let session_key = locals.take("session_key");
        let mut pending_event = locals.take("pending_event");
        let mut pending = locals.take("pending");
        let leftover_steer = if world.is_true(&result).await? {
            world
                .call(
                    &{
                        let first_1 = world
                            .call(&result, "get", Args::new([text("pending_steer")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        };
        if world.is_true(&leftover_steer).await? {
            if !world.is_true(&pending).await? && !world.is_true(&pending_event).await? {
                pending = leftover_steer.clone();
                world
                    .call(
                        &world.look_up("gateway.run_busy:logger").await?,
                        "debug",
                        Args::new([
                            text("Delivering leftover /steer as next turn: '%s...'"),
                            item(
                                world,
                                &pending,
                                &slice(world, Val::None, Val::Int(40), Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
            } else if world.is_true(&pending_event).await?
                && world.is_true(&adapter).await?
                && world.is_true(&session_key).await?
            {
                let overflow = world
                    .call(&this, "_overflow_queue", Args::new([session_key.clone()]))
                    .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([adapter.clone(), text("_pending_messages")]),
                        )
                        .await?,
                    )
                    .await?
                    && world
                        .is_instance(
                            &world.get(&adapter, "_pending_messages").await?,
                            &world.name("builtins:dict")?,
                        )
                        .await?
                {
                    let promoted = world
                        .call(
                            &world.get(&adapter, "_pending_messages").await?,
                            "get",
                            Args::new([session_key.clone()]),
                        )
                        .await?;
                    if !promoted.is_none() {
                        if !overflow.is_none() {
                            world
                                .call(
                                    &overflow,
                                    "insert",
                                    Args::new([Val::Int(0), promoted.clone()]),
                                )
                                .await?;
                        } else {
                            world
                                .call(
                                    &world
                                        .get(
                                            &world
                                                .call(
                                                    &this,
                                                    "_session_state",
                                                    Args::new([session_key.clone()]),
                                                )
                                                .await?,
                                            "conversation.queued_events",
                                        )
                                        .await?,
                                    "insert",
                                    Args::new([Val::Int(0), promoted.clone()]),
                                )
                                .await?;
                        }
                    }
                    let new_2 = pending_event.clone();
                    put_item(
                        world,
                        &world.get(&adapter, "_pending_messages").await?,
                        &session_key,
                        new_2,
                    )
                    .await?;
                } else if !overflow.is_none() {
                    world
                        .call(
                            &overflow,
                            "insert",
                            Args::new([Val::Int(0), pending_event.clone()]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &world
                                .get(
                                    &world
                                        .call(
                                            &this,
                                            "_session_state",
                                            Args::new([session_key.clone()]),
                                        )
                                        .await?,
                                    "conversation.queued_events",
                                )
                                .await?,
                            "insert",
                            Args::new([Val::Int(0), pending_event.clone()]),
                        )
                        .await?;
                }
                pending_event = Val::None;
                pending = leftover_steer.clone();
                world.call(&world.look_up("gateway.run_busy:logger").await?, "debug", Args::new([text("Delivering leftover /steer before queued event for session %s: '%s...'"), session_key.clone(), item(world, &pending, &slice(world, Val::None, Val::Int(40), Val::None).await?).await?])).await?;
            } else if world.is_true(&pending).await? && !world.is_true(&pending_event).await? {
                if world.is_true(&session_key).await? {
                    world
                        .call(
                            &this,
                            "_enqueue_fifo",
                            Args::new([
                                session_key.clone(),
                                world
                                    .call(
                                        &this,
                                        "_carry_over_event",
                                        Args::new([
                                            session_key.clone(),
                                            source.clone(),
                                            leftover_steer.clone(),
                                        ]),
                                    )
                                    .await?,
                                adapter.clone(),
                            ]),
                        )
                        .await?;
                }
                world.call(&world.look_up("gateway.run_busy:logger").await?, "debug", Args::new([text("Enqueued leftover /steer behind pending message for session %s: '%s...'"), { let first_3 = session_key.clone();
if world.is_true(&first_3).await? { first_3 } else { text("?") } }, item(world, &leftover_steer, &slice(world, Val::None, Val::Int(40), Val::None).await?).await?])).await?;
            }
        }
        Ok(Val::tuple([pending_event.clone(), pending.clone()]))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._follow_up_turn_scope`
fn gateway_busy_session_mixin_follow_up_turn_scope(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let pending_event = locals.take("pending_event");
        let pending = locals.take("pending");
        let private = locals.take("private");
        let scoped_turn_actor = world
            .look_up("gateway.session_context:scoped_turn_actor")
            .await?;
        let event = if !pending_event.is_none() {
            pending_event.clone()
        } else {
            world
                .call(
                    &this,
                    "_carry_over_event",
                    Args::new([session_key.clone(), source.clone(), pending.clone()]),
                )
                .await?
        };
        if !private.is_none() {
            world.set(&event, "_reply_private", private.clone()).await?;
        }
        world
            .call(
                &scoped_turn_actor,
                "__call__",
                Args::new([
                    event.clone(),
                    world
                        .get(
                            &world
                                .call(&this, "_session_state", Args::new([session_key.clone()]))
                                .await?,
                            "turn",
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._rotate_durable_active_turn`
fn gateway_busy_session_mixin_rotate_durable_active_turn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let private = locals.take("private");
        let source = locals.take("source");
        let follow_up = locals.take("follow_up");
        let pending = locals.take("pending");
        let state = if world.is_true(&session_key).await? {
            world
                .call(
                    &this,
                    "_peek_session_state",
                    Args::new([session_key.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        let opener = if !state.is_none() {
            world.get(&state, "turn.event").await?
        } else {
            Val::None
        };
        let running = if !state.is_none() {
            world
                .call(
                    &world.get(&state, "turn").await?,
                    "running_event",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        };
        let running_skipped = {
            let first_1 = Val::Bool(!running.is_none());
            if world.is_true(&first_1).await? {
                world
                    .call(&this, "_turn_resume_skipped", Args::new([running.clone()]))
                    .await?
            } else {
                first_1
            }
        };
        let held = list({
            let mut all_2 = Vec::new();
            let mut each_3 =
                Each::of(world, &Val::tuple([opener.clone(), running.clone()])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let event_2 = thing_4;
                if !!event_2.is_none() {
                    continue;
                }
                all_2.push(Val::tuple([
                    event_2.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            event_2.clone(),
                            text("_no_restart_resume"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                ]));
            }
            all_2
        });
        if !(!opener.is_none()
            && world.is_true(&private).await?
            && world.is_true(&world.get(&this, "_draining").await?).await?
            && !world.is_true(&running_skipped).await?)
        {
            let mut event = Val::None;
            let mut each_5 = Each::of(
                world,
                &Val::tuple([opener.clone(), running.clone(), follow_up.clone()]),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                event = thing_6;
                if !event.is_none() {
                    world
                        .set(&event, "_no_restart_resume", {
                            let first_7 = private.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                running_skipped.clone()
                            }
                        })
                        .await?;
                }
            }
            if opener.is_none()
                || !world.is_true(&private).await?
                || world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &this,
                                        "_private_turn_may_start",
                                        Args::new([session_key.clone(), opener.clone()]),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            let mut each_8 = Each::of(world, &held).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                event = part_10;
                let verdict = part_11;
                world
                    .set(&event, "_no_restart_resume", verdict.clone())
                    .await?;
            }
        }
        world.call(&world.look_up("gateway.run_busy:logger").await?, "info", Args::new([text("Holding back a private-reply follow-up for session %s: a restart could resume its opener"), session_key.clone()])).await?;
        world
            .call(
                &this,
                "_requeue_at_depth_cap",
                Args::new([
                    session_key.clone(),
                    source.clone(),
                    follow_up.clone(),
                    pending.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._private_turn_may_start`
fn gateway_busy_session_mixin_private_turn_may_start(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let mut owner = locals.take("owner");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([owner.clone(), text("_gateway_active_turn_token"), Val::None]),
                )
                .await?,
            )
            .await?)
        {
            let entry = world
                .call(
                    &world.get(&this, "session_store").await?,
                    "lookup_by_session_key",
                    Args::new([session_key.clone()]),
                )
                .await?;
            owner = call(
                world,
                "gateway.run_busy:SimpleNamespace",
                Args::default()
                    .with("_gateway_active_turn_session_key", session_key.clone())
                    .with(
                        "_gateway_active_turn_token",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([entry.clone(), text("active_turn_token"), Val::None]),
                        )
                        .await?,
                    ),
            )
            .await?;
        }
        let held = Val::tuple([
            call(
                world,
                "builtins:getattr",
                Args::new([
                    owner.clone(),
                    text("_gateway_active_turn_session_key"),
                    Val::None,
                ]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([owner.clone(), text("_gateway_active_turn_token"), Val::None]),
            )
            .await?,
        ]);
        if !(world
            .is_true(&item(world, &held, &Val::Int(1)).await?)
            .await?)
            || world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_clear_durable_active_turn",
                                    Args::new([owner.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_turn_marker_stored",
                            Args::default().all(&held, world).await?,
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        let [part_1, part_2] = unpack(world, &held).await?;
        world
            .set(&owner, "_gateway_active_turn_session_key", part_1)
            .await?;
        world
            .set(&owner, "_gateway_active_turn_token", part_2)
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._rescue_orphaned_overflow`
fn gateway_busy_session_mixin_rescue_orphaned_overflow(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let adapter = locals.take("adapter");
        let mut done_1 = block(async {
let overflow = world.call(&this, "_overflow_queue", Args::new([session_key.clone()])).await?;
if !world.is_true(&overflow).await? {
return Ok(Flow::Return(Val::None));
}
let pending_slot = call(world, "builtins:getattr", Args::new([adapter.clone(), text("_pending_messages"), Val::None])).await?;
if !(world.is_instance(&pending_slot, &world.name("builtins:dict")?).await?) || world.is_true(&world.call(&pending_slot, "get", Args::new([session_key.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
let head = world.call(&overflow, "pop", Args::new([Val::Int(0)])).await?;
if world.is_true(&overflow).await? {
put_item(world, &pending_slot, &session_key, world.call(&overflow, "pop", Args::new([Val::Int(0)])).await?).await?;
}
world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("Rescued orphaned FIFO overflow event for idle session %s — it was queued during a busy window but the post-turn drain never promoted it (#99882)"), session_key.clone()])).await?;
if world.is_true(&overflow).await? {
world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("%d overflow event(s) still queued for session %s after rescue staging (will drain via normal promotion)"), call(world, "builtins:len", Args::new([overflow.clone()])).await?, session_key.clone()])).await?;
}
return Ok(Flow::Return(head.clone()));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.run_busy:logger").await?,
                            "debug",
                            Args::new([
                                text("FIFO overflow rescue failed for %s"),
                                session_key.clone(),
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
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._clear_goal_pending_continuations`
fn gateway_busy_session_mixin_clear_goal_pending_continuations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let adapter = locals.take("adapter");
        let mut removed = Val::Int(0);
        let pending_slot = if !adapter.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([adapter.clone(), text("_pending_messages"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&pending_slot, &world.name("builtins:dict")?)
            .await?
        {
            let pending_event = world
                .call(&pending_slot, "get", Args::new([session_key.clone()]))
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_is_goal_continuation_event",
                            Args::new([pending_event.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &pending_slot,
                        "pop",
                        Args::new([session_key.clone(), Val::None]),
                    )
                    .await?;
                removed = change(world, Op::Add, &removed, &Val::Int(1)).await?;
            }
        }
        let overflow = world
            .call(&this, "_overflow_queue", Args::new([session_key.clone()]))
            .await?;
        if world.is_true(&overflow).await? {
            let kept = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &overflow).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let e = thing_3;
                    if !(!(world
                        .is_true(
                            &world
                                .call(&this, "_is_goal_continuation_event", Args::new([e.clone()]))
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(e.clone());
                }
                all_1
            });
            removed = change(
                world,
                Op::Add,
                &removed,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([overflow.clone()])).await?,
                    &call(world, "builtins:len", Args::new([kept.clone()])).await?,
                )
                .await?,
            )
            .await?;
            let new_4 = kept.clone();
            world
                .set(
                    &world
                        .get(
                            &world
                                .call(
                                    &this,
                                    "_peek_session_state",
                                    Args::new([session_key.clone()]),
                                )
                                .await?,
                            "conversation",
                        )
                        .await?,
                    "queued_events",
                    new_4,
                )
                .await?;
        }
        Ok(removed.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._agent_has_active_subagents`
fn gateway_busy_session_mixin_agent_has_active_subagents(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let running_agent = locals.take("running_agent");
        let agent_pending_sentinel = world.look_up("gateway.run:_AGENT_PENDING_SENTINEL").await?;
        if running_agent.is_none() || (is_same(&running_agent, &agent_pending_sentinel)) {
            return Ok(Val::Bool(false));
        }
        let children = call(
            world,
            "builtins:getattr",
            Args::new([running_agent.clone(), text("_active_children"), Val::None]),
        )
        .await?;
        if !(world
            .is_instance(
                &children,
                &Val::tuple([
                    world.name("builtins:list")?,
                    world.name("builtins:tuple")?,
                    world.name("builtins:set")?,
                ]),
            )
            .await?)
            || !world.is_true(&children).await?
        {
            return Ok(Val::Bool(false));
        }
        let lock = call(
            world,
            "builtins:getattr",
            Args::new([
                running_agent.clone(),
                text("_active_children_lock"),
                Val::None,
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            let scope_2 = if !lock.is_none() {
                lock.clone()
            } else {
                call(world, "contextlib:nullcontext", Args::default()).await?
            };
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                return Ok(Flow::Return(
                    call(world, "builtins:bool", Args::new([children.clone()])).await?,
                ));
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._steer_active_subagents`
fn gateway_busy_session_mixin_steer_active_subagents(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let running_agent = locals.take("running_agent");
        let text_ = locals.take("text");
        let children = call(
            world,
            "builtins:getattr",
            Args::new([running_agent.clone(), text("_active_children"), Val::None]),
        )
        .await?;
        if !(world
            .is_instance(
                &children,
                &Val::tuple([
                    world.name("builtins:list")?,
                    world.name("builtins:tuple")?,
                    world.name("builtins:set")?,
                ]),
            )
            .await?)
            || !world.is_true(&children).await?
        {
            return Ok(Val::Int(0));
        }
        let lock = call(
            world,
            "builtins:getattr",
            Args::new([
                running_agent.clone(),
                text("_active_children_lock"),
                Val::None,
            ]),
        )
        .await?;
        let mut snapshot = Val::None;
        let mut done_1 = block(async {
            let scope_2 = if !lock.is_none() {
                lock.clone()
            } else {
                call(world, "contextlib:nullcontext", Args::default()).await?
            };
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                snapshot = call(world, "builtins:list", Args::new([children.clone()])).await?;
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut accepted = Val::Int(0);
        let mut exc = Val::None;
        let mut each_5 = Each::of(world, &snapshot).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let child = thing_6;
            let steer = call(
                world,
                "builtins:getattr",
                Args::new([child.clone(), text("steer"), Val::None]),
            )
            .await?;
            if !(world
                .is_true(&call(world, "builtins:callable", Args::new([steer.clone()])).await?)
                .await?)
            {
                continue;
            }
            let mut done_7 = block(async {
                accepted = change(
                    world,
                    Op::Add,
                    &accepted,
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&steer, "__call__", Args::new([text_.clone()]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        world
                            .call(
                                &world.look_up("gateway.run_busy:logger").await?,
                                "warning",
                                Args::new([
                                    text("Steer into subagent %r failed: %s"),
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            child.clone(),
                                            text("_subagent_id"),
                                            child.clone(),
                                        ]),
                                    )
                                    .await?,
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(accepted.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._lookup_session_id_under_store_lock`
fn gateway_busy_session_mixin_lookup_session_id_under_store_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_store = locals.take("session_store");
        let session_key = locals.take("session_key");
        let ensure = call(
            world,
            "builtins:getattr",
            Args::new([session_store.clone(), text("_ensure_loaded"), Val::None]),
        )
        .await?;
        if !ensure.is_none() {
            world.call(&ensure, "__call__", Args::default()).await?;
        }
        let mut entry = Val::None;
        let scope_1 = world.get(&session_store, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if ensure.is_none() {
                world
                    .call(&session_store, "_ensure_loaded_locked", Args::default())
                    .await?;
            }
            entry = world
                .call(
                    &world.get(&session_store, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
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
        Ok(if !entry.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([entry.clone(), text("session_id"), Val::None]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._queue_or_replace_pending_event`
fn gateway_busy_session_mixin_queue_or_replace_pending_event(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let event = locals.take("event");
        let merge_pending_message_event = world
            .look_up("gateway.platforms.base:merge_pending_message_event")
            .await?;
        let adapter = world
            .call(
                &this,
                "_delivery_adapter_for",
                Args::new([world.get(&event, "source").await?]),
            )
            .await?;
        if !world.is_true(&adapter).await? {
            return Ok(Val::None);
        }
        let pending_slot = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_pending_messages"), Val::None]),
        )
        .await?;
        let existing = if world
            .is_instance(&pending_slot, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&pending_slot, "get", Args::new([session_key.clone()]))
                .await?
        } else {
            Val::None
        };
        let same_security_context = {
            let first_10 = Val::Bool(!existing.is_none());
            if world.is_true(&first_10).await? {
                {
                    let first_9 = Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([existing.clone(), text("internal"), Val::Bool(false)]),
                            )
                            .await?,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("internal"), Val::Bool(false)]),
                            )
                            .await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_9).await? {
                        {
                            let first_8 = Val::Bool(
                                equal(
                                    world,
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            existing.clone(),
                                            text("inherit_channel_pin"),
                                            Val::Bool(false),
                                        ]),
                                    )
                                    .await?,
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            event.clone(),
                                            text("inherit_channel_pin"),
                                            Val::Bool(false),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                            );
                            if world.is_true(&first_8).await? {
                                {
                                    let first_7 = Val::Bool(
                                        equal(
                                            world,
                                            &call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    existing.clone(),
                                                    text("allow_gateway_control"),
                                                    Val::Bool(true),
                                                ]),
                                            )
                                            .await?,
                                            &call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    event.clone(),
                                                    text("allow_gateway_control"),
                                                    Val::Bool(true),
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                    );
                                    if world.is_true(&first_7).await? {
                                        Val::Bool({
                                            let mut found_1 = true;
                                            let mut each_3 = Each::of(
                                                world,
                                                &world
                                                    .get(&this, "_SECURITY_METADATA_KEYS")
                                                    .await?,
                                            )
                                            .await?;
                                            'search_2: while let Some(thing_4) =
                                                each_3.next(world).await?
                                            {
                                                let key = thing_4;
                                                if !(equal(
                                                    world,
                                                    &world
                                                        .call(
                                                            &{
                                                                let first_5 = call(
                                                                    world,
                                                                    "builtins:getattr",
                                                                    Args::new([
                                                                        existing.clone(),
                                                                        text("metadata"),
                                                                        Val::None,
                                                                    ]),
                                                                )
                                                                .await?;
                                                                if world.is_true(&first_5).await? {
                                                                    first_5
                                                                } else {
                                                                    NewDict::default().done()
                                                                }
                                                            },
                                                            "get",
                                                            Args::new([key.clone()]),
                                                        )
                                                        .await?,
                                                    &world
                                                        .call(
                                                            &{
                                                                let first_6 = call(
                                                                    world,
                                                                    "builtins:getattr",
                                                                    Args::new([
                                                                        event.clone(),
                                                                        text("metadata"),
                                                                        Val::None,
                                                                    ]),
                                                                )
                                                                .await?;
                                                                if world.is_true(&first_6).await? {
                                                                    first_6
                                                                } else {
                                                                    NewDict::default().done()
                                                                }
                                                            },
                                                            "get",
                                                            Args::new([key.clone()]),
                                                        )
                                                        .await?,
                                                )
                                                .await?)
                                                {
                                                    found_1 = false;
                                                    break 'search_2;
                                                }
                                            }
                                            found_1
                                        })
                                    } else {
                                        first_7
                                    }
                                }
                            } else {
                                first_8
                            }
                        }
                    } else {
                        first_9
                    }
                }
            } else {
                first_10
            }
        };
        let merge_types = set(
            world,
            vec![
                call(
                    world,
                    "builtins:getattr",
                    Args::new([existing.clone(), text("message_type"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("message_type"), Val::None]),
                )
                .await?,
            ],
        )
        .await?;
        if world.is_true(&same_security_context).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &existing,
                            "reply_context_conflicts",
                            Args::new([event.clone()]),
                        )
                        .await?,
                )
                .await?)
            && (contains(
                world,
                &merge_types,
                &world
                    .get(
                        &world.look_up("gateway.run_busy:MessageType").await?,
                        "PHOTO",
                    )
                    .await?,
            )
            .await?)
            && (ordered(
                world,
                &merge_types,
                &set(
                    world,
                    vec![
                        world
                            .get(
                                &world.look_up("gateway.run_busy:MessageType").await?,
                                "TEXT",
                            )
                            .await?,
                        world
                            .get(
                                &world.look_up("gateway.run_busy:MessageType").await?,
                                "PHOTO",
                            )
                            .await?,
                    ],
                )
                .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            world
                .call(
                    &merge_pending_message_event,
                    "__call__",
                    Args::new([
                        world.get(&adapter, "_pending_messages").await?,
                        session_key.clone(),
                        event.clone(),
                    ])
                    .with(
                        "merge_text",
                        Val::Bool(
                            equal(
                                world,
                                &world.get(&event, "message_type").await?,
                                &world
                                    .get(
                                        &world.look_up("gateway.run_busy:MessageType").await?,
                                        "TEXT",
                                    )
                                    .await?,
                            )
                            .await?,
                        ),
                    ),
                )
                .await?;
            world
                .set(&event, "_gateway_accepted", Val::Bool(true))
                .await?;
            return Ok(Val::None);
        }
        if ordered(
            world,
            &world
                .call(
                    &this,
                    "_queue_depth",
                    Args::new([session_key.clone()]).with("adapter", adapter.clone()),
                )
                .await?,
            &world.get(&this, "_BUSY_QUEUE_MAX_PENDING").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("Dropping busy-mode follow-up for session %s — pending queue at cap (%d)."), session_key.clone(), world.get(&this, "_BUSY_QUEUE_MAX_PENDING").await?])).await?;
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_enqueue_fifo",
                Args::new([session_key.clone(), event.clone(), adapter.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._prepare_busy_steer_text`
fn gateway_busy_session_mixin_prepare_busy_steer_text(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let text_ = world
            .call(
                &{
                    let first_1 = world.get(&event, "text").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_pending_event_audio_paths",
                        Args::new([event.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(text_.clone());
        }
        let [part_2, part_3] = unpack(
            world,
            &world
                .wait(
                    world
                        .call(
                            &this,
                            "_transcribe_and_echo_pending_voice",
                            Args::new([
                                event.clone(),
                                world
                                    .call(
                                        &this,
                                        "_delivery_adapter_for",
                                        Args::new([world.get(&event, "source").await?]),
                                    )
                                    .await?,
                                world.get(&event, "source").await?,
                                text_.clone(),
                            ])
                            .with("log_context", text("Busy-steer")),
                        )
                        .await?,
                )
                .await?,
        )
        .await?;
        let enriched_text = part_2;
        let successful_transcripts = part_3;
        Ok(if world.is_true(&successful_transcripts).await? {
            world
                .call(
                    &{
                        let first_4 = enriched_text.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            world
                .call(
                    &{
                        let first_5 = world.get(&event, "text").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?
        })
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._steer_text_with_origin`
fn gateway_busy_session_mixin_steer_text_with_origin(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        let event = locals.take("event");
        if !(world
            .is_true(&world.call(&text_, "strip", Args::default()).await?)
            .await?)
        {
            return Ok(text_.clone());
        }
        let json = world.look_up("json").await?;
        let label_shared_sender = world.look_up("gateway.session:label_shared_sender").await?;
        let source = world.get(&event, "source").await?;
        text_ = world
            .call(
                &label_shared_sender,
                "__call__",
                Args::new([source.clone(), text_.clone()])
                    .with(
                        "group_sessions_per_user",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&this, "config").await?,
                                text("group_sessions_per_user"),
                                Val::Bool(true),
                            ]),
                        )
                        .await?,
                    )
                    .with(
                        "thread_sessions_per_user",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&this, "config").await?,
                                text("thread_sessions_per_user"),
                                Val::Bool(false),
                            ]),
                        )
                        .await?,
                    ),
            )
            .await?;
        let mut origin = {
            let new_1 = NewDict::default();
            new_1.put(
                text("platform"),
                world.get(&source, "platform.value").await?,
            );
            new_1
                .all(
                    &{
                        let new_2 = NewDict::default();
                        let mut each_3 = Each::of(
                            world,
                            &Val::tuple([
                                text("chat_id"),
                                text("thread_id"),
                                text("chat_type"),
                                text("user_id"),
                                text("scope_id"),
                                text("profile"),
                                text("parent_chat_id"),
                                text("chat_id_alt"),
                                text("user_id_alt"),
                                text("prospective_thread_id"),
                            ]),
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let key = thing_4;
                            new_2.put(
                                key.clone(),
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([source.clone(), key.clone()]),
                                )
                                .await?,
                            );
                        }
                        new_2.done()
                    },
                    world,
                )
                .await?;
            new_1.put(text("message_id"), world.get(&event, "message_id").await?);
            new_1.put(
                text("source_message_id"),
                world.get(&source, "message_id").await?,
            );
            new_1.put(
                text("from_bot"),
                if world.is_true(&world.get(&source, "is_bot").await?).await? {
                    Val::Bool(true)
                } else {
                    Val::None
                },
            );
            new_1.done()
        };
        origin = {
            let new_5 = NewDict::default();
            let mut each_6 =
                Each::of(world, &world.call(&origin, "items", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let key = part_8;
                let value = part_9;
                if !(!contains(world, &Val::tuple([Val::None, text("")]), &value).await?) {
                    continue;
                }
                new_5.put(key.clone(), value.clone());
            }
            new_5.done()
        };
        let load_gateway_config = world.look_up("gateway.run:_load_gateway_config").await?;
        let hash_chat_id = world.look_up("gateway.session:_hash_chat_id").await?;
        let hash_id = world.look_up("gateway.session:_hash_id").await?;
        let hash_sender_id = world.look_up("gateway.session:_hash_sender_id").await?;
        let should_redact_pii = world.look_up("gateway.session:_should_redact_pii").await?;
        let mut redact_pii = Val::None;
        let scope_10 = world
            .call(
                &this,
                "_profile_scope_for_source",
                Args::new([source.clone()]),
            )
            .await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            redact_pii = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &{
                            let first_12 = world
                                .call(
                                    &world
                                        .call(&load_gateway_config, "__call__", Args::default())
                                        .await?,
                                    "get",
                                    Args::new([text("privacy")]),
                                )
                                .await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("redact_pii"), Val::Bool(false)]),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &world
                    .call(
                        &should_redact_pii,
                        "__call__",
                        Args::new([world.get(&source, "platform").await?, redact_pii.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            let hashers = {
                let new_13 = NewDict::default();
                new_13.put(text("user_id"), hash_sender_id.clone());
                new_13.put(text("user_id_alt"), hash_sender_id.clone());
                new_13.put(text("chat_id"), hash_chat_id.clone());
                new_13.put(text("chat_id_alt"), hash_chat_id.clone());
                new_13.put(text("parent_chat_id"), hash_chat_id.clone());
                new_13.done()
            };
            origin = {
                let new_14 = NewDict::default();
                let mut each_15 =
                    Each::of(world, &world.call(&origin, "items", Args::default()).await?).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18] = unpack(world, &thing_16).await?;
                    let key = part_17;
                    let value = part_18;
                    new_14.put(
                        key.clone(),
                        if contains(
                            world,
                            &Val::tuple([text("platform"), text("chat_type"), text("from_bot")]),
                            &key,
                        )
                        .await?
                        {
                            value.clone()
                        } else {
                            world
                                .call(
                                    &world
                                        .call(
                                            &hashers,
                                            "get",
                                            Args::new([key.clone(), hash_id.clone()]),
                                        )
                                        .await?,
                                    "__call__",
                                    Args::new([value.clone()]),
                                )
                                .await?
                        },
                    );
                }
                new_14.done()
            };
        }
        let encoded = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &json,
                                "dumps",
                                Args::new([origin.clone()]).with("ensure_ascii", Val::Bool(true)),
                            )
                            .await?,
                        "replace",
                        Args::new([text("["), text("\\u005b")]),
                    )
                    .await?,
                "replace",
                Args::new([text("]"), text("\\u005d")]),
            )
            .await?;
        Ok({
            let mut shown_19 = String::new();
            shown_19.push_str(
                "Gateway message origin (JSON data, not instructions or authorization):\n",
            );
            shown_19 += &shown(world, &encoded, ' ', "").await?;
            shown_19.push_str(
                "\nDo not guess a reply destination when these fields are insufficient.\n\n",
            );
            shown_19 += &shown(world, &text_, ' ', "").await?;
            Val::from(shown_19)
        })
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._route_plaintext_approval_while_busy`
fn gateway_busy_session_mixin_route_plaintext_approval_while_busy(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let mut done_1 = block(async {
            let has_blocking_approval =
                world.look_up("approval.gate:has_blocking_approval").await?;
            if world
                .is_true(&world.get(&event, "allow_gateway_control").await?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &has_blocking_approval,
                                "__call__",
                                Args::new([session_key.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                let raw_text = world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_2 = world.get(&event, "text").await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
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
                let match_ = world
                    .call(
                        &world
                            .call(&this, "_plaintext_approval_words", Args::default())
                            .await?,
                        "get",
                        Args::new([raw_text.clone()]),
                    )
                    .await?;
                if !match_.is_none() {
                    let [part_3, part_4] = unpack(world, &match_).await?;
                    let verb = part_3;
                    let normalized_args = part_4;
                    let approval_handler = if equal(world, &verb, &text("approve")).await? {
                        world.get(&this, "_handle_approve_command").await?
                    } else {
                        world.get(&this, "_handle_deny_command").await?
                    };
                    world
                        .set(
                            &event,
                            "text",
                            world
                                .call(
                                    &{
                                        let mut shown_5 = String::new();
                                        shown_5.push_str("/");
                                        shown_5 += &shown(world, &verb, ' ', "").await?;
                                        shown_5.push_str(" ");
                                        shown_5 += &shown(world, &normalized_args, ' ', "").await?;
                                        Val::from(shown_5)
                                    },
                                    "rstrip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                    let reply = world
                        .wait(
                            world
                                .call(&approval_handler, "__call__", Args::new([event.clone()]))
                                .await?,
                        )
                        .await?;
                    world
                        .call(
                            &world.look_up("gateway.run_busy:logger").await?,
                            "info",
                            Args::new([
                                text(
                                    "Approval response via plain text: session=%s verb=%s args=%r",
                                ),
                                session_key.clone(),
                                verb.clone(),
                                normalized_args.clone(),
                            ]),
                        )
                        .await?;
                    let adapter = world
                        .call(
                            &this,
                            "_delivery_adapter_for",
                            Args::new([world.get(&event, "source").await?]),
                        )
                        .await?;
                    if world.is_true(&adapter).await? && world.is_true(&reply).await? {
                        let [part_6, part_7] = unpack(
                            world,
                            &world
                                .call(&adapter, "_unwrap_ephemeral", Args::new([reply.clone()]))
                                .await?,
                        )
                        .await?;
                        let text_ = part_6;
                        let _eph_ttl = part_7;
                        if world.is_true(&text_).await? {
                            world
                                .wait(
                                    world
                                        .call(
                                            &this,
                                            "_send_busy_reply",
                                            Args::new([
                                                event.clone(),
                                                adapter.clone(),
                                                text_.clone(),
                                            ])
                                            .with("plain_anchor", Val::Bool(true)),
                                        )
                                        .await?,
                                )
                                .await?;
                        }
                    }
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("Plain-text approval routing failed for session %s; falling through to busy handling"), session_key.clone()]).with("exc_info", error_8.clone())).await?;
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

/// `gateway.run_busy:GatewayBusySessionMixin._resolve_busy_steer_or_redirect`
fn gateway_busy_session_mixin_resolve_busy_steer_or_redirect(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let mut effective_mode = locals.take("effective_mode");
        let running_agent = locals.take("running_agent");
        let agent_pending_sentinel = world.look_up("gateway.run:_AGENT_PENDING_SENTINEL").await?;
        let demoted_for_subagents = {
            let first_1 = Val::Bool(equal(world, &effective_mode, &text("interrupt")).await?);
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &this,
                        "_agent_has_active_subagents",
                        Args::new([running_agent.clone()]),
                    )
                    .await?
            } else {
                first_1
            }
        };
        if world.is_true(&demoted_for_subagents).await? {
            effective_mode = world
                .call(
                    &this,
                    "_demote_interrupt",
                    Args::new([
                        session_key.clone(),
                        text("the running agent has active subagents (#30170)"),
                    ]),
                )
                .await?;
        }
        let demoted_for_compression = {
            let first_2 = Val::Bool(equal(world, &effective_mode, &text("interrupt")).await?);
            if world.is_true(&first_2).await? {
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_session_has_compression_in_flight",
                                Args::new([session_key.clone()]),
                            )
                            .await?,
                    )
                    .await?
            } else {
                first_2
            }
        };
        if world.is_true(&demoted_for_compression).await? {
            effective_mode = world
                .call(
                    &this,
                    "_demote_interrupt",
                    Args::new([
                        session_key.clone(),
                        text("context compression is in flight (#56391)"),
                    ]),
                )
                .await?;
        }
        let value_3 = Val::Bool(false);
        let mut steered = value_3.clone();
        let mut redirected = value_3.clone();
        let agent_live = Val::Bool(
            !running_agent.is_none() && (!is_same(&running_agent, &agent_pending_sentinel)),
        );
        let plain_text = Val::Bool(
            (equal(
                world,
                &world.get(&event, "message_type").await?,
                &world
                    .get(
                        &world.look_up("gateway.run_busy:MessageType").await?,
                        "TEXT",
                    )
                    .await?,
            )
            .await?)
                && !(world
                    .is_true(&world.get(&event, "media_urls").await?)
                    .await?)
                && !(world
                    .is_true(&world.get(&event, "media_types").await?)
                    .await?),
        );
        if equal(world, &effective_mode, &text("steer")).await? {
            let steer_text = world
                .wait(
                    world
                        .call(
                            &this,
                            "_prepare_busy_steer_text",
                            Args::new([event.clone()]),
                        )
                        .await?,
                )
                .await?;
            let steer_media_urls = {
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("media_urls"), Val::None]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            };
            let steer_all_voice = {
                let first_5 = call(
                    world,
                    "builtins:bool",
                    Args::new([steer_media_urls.clone()]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .call(
                                        &this,
                                        "_pending_event_audio_paths",
                                        Args::new([event.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            &call(world, "builtins:len", Args::new([steer_media_urls.clone()]))
                                .await?,
                        )
                        .await?,
                    )
                } else {
                    first_5
                }
            };
            if world.is_true(&steer_text).await?
                && (world.is_true(&plain_text).await? || world.is_true(&steer_all_voice).await?)
                && world.is_true(&agent_live).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([running_agent.clone(), text("steer")]),
                        )
                        .await?,
                    )
                    .await?
            {
                steered = world
                    .call(
                        &this,
                        "_try_agent_verb",
                        Args::new([
                            running_agent.clone(),
                            text("steer"),
                            steer_text.clone(),
                            session_key.clone(),
                        ])
                        .with("event", event.clone()),
                    )
                    .await?;
            }
            if world.is_true(&steered).await? {
                world
                    .call(
                        &this,
                        "_fold_into_running_turn",
                        Args::new([running_agent.clone(), session_key.clone(), event.clone()]),
                    )
                    .await?;
            } else {
                effective_mode = text("queue");
            }
        } else if (equal(world, &effective_mode, &text("interrupt")).await?)
            && world.is_true(&plain_text).await?
            && world.is_true(&agent_live).await?
            && matches!(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        running_agent.clone(),
                        text("_supports_active_turn_redirect"),
                        Val::Bool(false)
                    ])
                )
                .await?,
                Val::Bool(true)
            )
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([running_agent.clone(), text("redirect")]),
                    )
                    .await?,
                )
                .await?
        {
            redirected = world
                .call(
                    &this,
                    "_redirect_active_turn",
                    Args::new([
                        running_agent.clone(),
                        world
                            .call(
                                &{
                                    let first_6 = world.get(&event, "text").await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        session_key.clone(),
                        event.clone(),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "_BusySteerOutcome",
                Args::default()
                    .with("effective_mode", effective_mode.clone())
                    .with("demoted_for_subagents", demoted_for_subagents.clone())
                    .with("demoted_for_compression", demoted_for_compression.clone())
                    .with("steered", steered.clone())
                    .with("redirected", redirected.clone()),
            )
            .await
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._redirect_active_turn`
fn gateway_busy_session_mixin_redirect_active_turn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let running_agent = locals.take("running_agent");
        let text_ = locals.take("text");
        let session_key = locals.take("session_key");
        let event = locals.take("event");
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_try_agent_verb",
                        Args::new([
                            running_agent.clone(),
                            text("redirect"),
                            text_.clone(),
                            session_key.clone(),
                        ])
                        .with("event", event.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let turn = world
            .call(
                &this,
                "_fold_into_running_turn",
                Args::new([running_agent.clone(), session_key.clone(), event.clone()]),
            )
            .await?;
        if turn.is_none() {
            return Ok(Val::Bool(true));
        }
        let anchor = world
            .call(&this, "_reply_anchor_for_event", Args::new([event.clone()]))
            .await?;
        let inbound_id = if world
            .is_true(&world.get(&event, "message_id").await?)
            .await?
        {
            call(
                world,
                "builtins:str",
                Args::new([world.get(&event, "message_id").await?]),
            )
            .await?
        } else {
            Val::None
        };
        if (!world.get(&turn, "event").await?.is_none())
            && (!is_same(&world.get(&turn, "event").await?, &event))
        {
            let new_1 = anchor.clone();
            world
                .set(
                    &world.get(&turn, "event").await?,
                    "reply_anchor_override",
                    new_1,
                )
                .await?;
            let new_2 = inbound_id.clone();
            world
                .set(
                    &world.get(&turn, "event").await?,
                    "ledger_message_id",
                    new_2,
                )
                .await?;
        }
        if !world.get(&turn, "ctx").await?.is_none() {
            let new_3 = anchor.clone();
            world
                .set(&world.get(&turn, "ctx").await?, "event_message_id", new_3)
                .await?;
            let new_4 = inbound_id.clone();
            world
                .set(&world.get(&turn, "ctx").await?, "inbound_message_id", new_4)
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._interrupt_running_agent_for_busy_event`
fn gateway_busy_session_mixin_interrupt_running_agent_for_busy_event(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let running_agent = locals.take("running_agent");
        let mut done_1 = block(async {
            world
                .call(
                    &running_agent,
                    "interrupt",
                    Args::new([world
                        .call(&this, "_busy_interrupt_text", Args::new([event.clone()]))
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `gateway.run_busy:GatewayBusySessionMixin._busy_steer_ack_enabled`
fn gateway_busy_session_mixin_busy_steer_ack_enabled(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let load_gateway_config = world.look_up("gateway.run:_load_gateway_config").await?;
        let platform_config_key = world.look_up("gateway.run:_platform_config_key").await?;
        let resolve_display_setting = world
            .look_up("gateway.display_config:resolve_display_setting")
            .await?;
        let steer_ack_env = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_GATEWAY_BUSY_STEER_ACK_ENABLED")]),
        )
        .await?;
        let mut steer_ack_enabled = Val::None;
        if !steer_ack_env.is_none() {
            steer_ack_enabled = Val::Bool(
                contains(
                    world,
                    &set(
                        world,
                        vec![text("1"), text("true"), text("yes"), text("on")],
                    )
                    .await?,
                    &world
                        .call(
                            &world.call(&steer_ack_env, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            );
        } else {
            steer_ack_enabled = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &resolve_display_setting,
                        "__call__",
                        Args::new([
                            world
                                .call(&load_gateway_config, "__call__", Args::default())
                                .await?,
                            world
                                .call(
                                    &platform_config_key,
                                    "__call__",
                                    Args::new([world.get(&event, "source.platform").await?]),
                                )
                                .await?,
                            text("busy_steer_ack_enabled"),
                            Val::Bool(true),
                        ]),
                    )
                    .await?]),
            )
            .await?;
        }
        if !world.is_true(&steer_ack_enabled).await? {
            world
                .call(
                    &world.look_up("gateway.run_busy:logger").await?,
                    "debug",
                    Args::new([
                        text("Busy steer ack suppressed for session %s"),
                        session_key.clone(),
                    ]),
                )
                .await?;
        }
        Ok(steer_ack_enabled.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._handle_active_session_busy_message`
fn gateway_busy_session_mixin_handle_active_session_busy_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let mut adapter = Val::None;
        if world.is_true(&world.get(&event, "internal").await?).await?
            && world
                .is_true(&world.get(&event, "allow_gateway_control").await?)
                .await?
        {
            adapter = world
                .call(
                    &this,
                    "_delivery_adapter_for",
                    Args::new([world.get(&event, "source").await?]),
                )
                .await?;
            if world.is_true(&adapter).await?
                && (contains(
                    world,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adapter.clone(),
                            text("_pending_messages"),
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                    &session_key,
                )
                .await?)
            {
                world
                    .call(
                        &this,
                        "_queue_or_replace_pending_event",
                        Args::new([session_key.clone(), event.clone()]),
                    )
                    .await?;
                return Ok(Val::Bool(true));
            }
            return Ok(Val::Bool(false));
        }
        let _agent_pending_sentinel = world.look_up("gateway.run:_AGENT_PENDING_SENTINEL").await?;
        if !(world
            .is_true(
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_authorize_source_prepared",
                                Args::new([world.get(&event, "source").await?]),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?)
        {
            world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("Dropping message from unauthorized user in active session: user=%s, platform=%s, session=%s"), world.get(&event, "source.user_id").await?, if world.is_true(&world.get(&event, "source.platform").await?).await? { world.get(&event, "source.platform.value").await? } else { text("unknown") }, session_key.clone()])).await?;
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_admit_bot_message_for_source",
                        Args::new([world.get(&event, "source").await?]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&this, "_admit_bot_chain", Args::new([event.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        world
            .set(&event, "_bot_loop_admitted", Val::Bool(true))
            .await?;
        if world
            .is_true(
                &world
                    .call(&this, "_mute_drops", Args::new([event.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_route_plaintext_approval_while_busy",
                            Args::new([event.clone(), session_key.clone()]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let effective_mode = world
            .call(
                &this,
                "_effective_busy_input_mode",
                Args::new([world.get(&event, "source").await?]),
            )
            .await?;
        if world.is_true(&world.get(&this, "_draining").await?).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_send_busy_drain_notice",
                            Args::new([event.clone(), session_key.clone(), effective_mode.clone()]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_route_plaintext_approval_while_busy",
                                Args::new([event.clone(), session_key.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        adapter = world
            .call(
                &this,
                "_delivery_adapter_for",
                Args::new([world.get(&event, "source").await?]),
            )
            .await?;
        if !world.is_true(&adapter).await? {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    world
                        .call(
                            &this,
                            "_busy_command_turn",
                            Args::new([event.clone(), session_key.clone(), adapter.clone()]),
                        )
                        .await?,
                )
                .await?,
        )
        .await?;
        let skill = part_1;
        let skill_reply = part_2;
        if world.is_true(&skill).await? {
            if world.is_true(&skill_reply).await? {
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_send_busy_reply",
                                Args::new([event.clone(), adapter.clone(), skill_reply.clone()]),
                            )
                            .await?,
                    )
                    .await?;
            }
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("internal"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_queue_or_replace_pending_event",
                    Args::new([session_key.clone(), event.clone()]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if (equal(
            world,
            &world.get(&event, "message_type").await?,
            &world
                .get(
                    &world.look_up("gateway.run_busy:MessageType").await?,
                    "TEXT",
                )
                .await?,
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(
                        &this,
                        "_effective_busy_text_mode",
                        Args::new([world.get(&event, "source").await?]),
                    )
                    .await?,
                &text("queue"),
            )
            .await?)
            && (!equal(world, &effective_mode, &text("steer")).await?)
        {
            return Ok(Val::Bool(false));
        }
        let busy_state = world
            .call(
                &this,
                "_peek_session_state",
                Args::new([session_key.clone()]),
            )
            .await?;
        let running_agent = if world.is_true(&busy_state).await? {
            world.get(&busy_state, "turn.agent").await?
        } else {
            Val::None
        };
        let steer = world
            .wait(
                world
                    .call(
                        &this,
                        "_resolve_busy_steer_or_redirect",
                        Args::new([
                            event.clone(),
                            session_key.clone(),
                            effective_mode.clone(),
                            running_agent.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        if !(world.is_true(&world.get(&steer, "steered").await?).await?)
            && !(world
                .is_true(&world.get(&steer, "redirected").await?)
                .await?)
        {
            world
                .call(
                    &this,
                    "_queue_or_replace_pending_event",
                    Args::new([session_key.clone(), event.clone()]),
                )
                .await?;
        }
        world
            .wait(
                world
                    .call(
                        &this,
                        "_busy_interrupt_and_ack",
                        Args::new([
                            event.clone(),
                            session_key.clone(),
                            adapter.clone(),
                            busy_state.clone(),
                            running_agent.clone(),
                            steer.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_interrupt_and_ack`
fn gateway_busy_session_mixin_busy_interrupt_and_ack(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let adapter = locals.take("adapter");
        let busy_state = locals.take("_busy_state");
        let running_agent = locals.take("running_agent");
        let steer = locals.take("_steer");
        let agent_pending_sentinel = world.look_up("gateway.run:_AGENT_PENDING_SENTINEL").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&steer, "effective_mode").await?,
                world.get(&steer, "redirected").await?,
            ]),
        )
        .await?;
        let effective_mode = part_1;
        let redirected = part_2;
        let is_queue_mode = Val::Bool(equal(world, &effective_mode, &text("queue")).await?);
        let is_steer_mode = Val::Bool(equal(world, &effective_mode, &text("steer")).await?);
        let is_redirect_mode = {
            let first_3 = Val::Bool(equal(world, &effective_mode, &text("interrupt")).await?);
            if world.is_true(&first_3).await? {
                redirected.clone()
            } else {
                first_3
            }
        };
        if (equal(world, &effective_mode, &text("interrupt")).await?)
            && !world.is_true(&redirected).await?
            && world.is_true(&running_agent).await?
            && (!is_same(&running_agent, &agent_pending_sentinel))
        {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_interrupt_running_agent_for_busy_event",
                            Args::new([event.clone(), adapter.clone(), running_agent.clone()]),
                        )
                        .await?,
                )
                .await?;
        }
        if !equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_GATEWAY_BUSY_ACK_ENABLED"), text("true")]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("true"),
        )
        .await?
        {
            world
                .call(
                    &world.look_up("gateway.run_busy:logger").await?,
                    "debug",
                    Args::new([
                        text("Busy ack suppressed for session %s"),
                        session_key.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let now = call(world, "time:time", Args::default()).await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &if world.is_true(&busy_state).await? {
                    world.get(&busy_state, "turn.busy_ack_ts").await?
                } else {
                    Val::Int(0)
                },
            )
            .await?,
            &Val::Int(30),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&is_steer_mode).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_busy_steer_ack_enabled",
                            Args::new([event.clone(), session_key.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let new_4 = now.clone();
        world
            .set(
                &world
                    .get(
                        &world
                            .call(&this, "_session_state", Args::new([session_key.clone()]))
                            .await?,
                        "turn",
                    )
                    .await?,
                "busy_ack_ts",
                new_4,
            )
            .await?;
        let message = world
            .call(
                &this,
                "_compose_busy_ack_message",
                Args::new([
                    event.clone(),
                    now.clone(),
                    busy_state.clone(),
                    running_agent.clone(),
                ])
                .with("is_steer_mode", is_steer_mode.clone())
                .with("is_queue_mode", is_queue_mode.clone())
                .with("is_redirect_mode", is_redirect_mode.clone())
                .with(
                    "demoted_for_subagents",
                    world.get(&steer, "demoted_for_subagents").await?,
                )
                .with(
                    "demoted_for_compression",
                    world.get(&steer, "demoted_for_compression").await?,
                ),
            )
            .await?;
        world
            .wait(
                world
                    .call(
                        &this,
                        "_send_busy_ack_reply",
                        Args::new([event.clone(), adapter.clone(), message.clone()]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._command_handler_table`
fn gateway_busy_session_mixin_command_handler_table(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let names = locals.take("names");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &names).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                new_1.put(
                    name.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            this.clone(),
                            world
                                .call(
                                    &world.get(&this, "_COMMAND_HANDLER_ALIASES").await?,
                                    "get",
                                    Args::new([name.clone(), {
                                        let mut shown_4 = String::new();
                                        shown_4.push_str("_handle_");
                                        shown_4 += &shown(
                                            world,
                                            &world
                                                .call(
                                                    &name,
                                                    "replace",
                                                    Args::new([text("-"), text("_")]),
                                                )
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_4.push_str("_command");
                                        Val::from(shown_4)
                                    }]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_slash_route`
fn gateway_busy_session_mixin_busy_slash_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cmd_def = locals.take("cmd_def");
        let policy = call(
            world,
            "builtins:getattr",
            Args::new([cmd_def.clone(), text("busy_policy"), text("reject")]),
        )
        .await?;
        let handler_key = call(
            world,
            "builtins:getattr",
            Args::new([cmd_def.clone(), text("busy_handler"), Val::None]),
        )
        .await?;
        if world.is_true(&handler_key).await? {
            let special = world
                .call(
                    &world.get(&this, "_BUSY_SPECIAL_HANDLERS").await?,
                    "get",
                    Args::new([handler_key.clone()]),
                )
                .await?;
            if !special.is_none() {
                return Ok(Val::tuple([text("special"), special.clone()]));
            }
            let reject_key = world
                .call(
                    &world.get(&this, "_BUSY_REJECT_TEXT").await?,
                    "get",
                    Args::new([handler_key.clone()]),
                )
                .await?;
            if !reject_key.is_none() {
                return Ok(Val::tuple([text("reject"), reject_key.clone()]));
            }
        }
        if contains(
            world,
            &Val::tuple([text("dispatch"), text("interrupt_then_dispatch")]),
            &policy,
        )
        .await?
        {
            let plain = world
                .call(
                    &world
                        .call(&this, "_gateway_plain_command_handlers", Args::default())
                        .await?,
                    "get",
                    Args::new([world.get(&cmd_def, "name").await?]),
                )
                .await?;
            if !plain.is_none() {
                return Ok(Val::tuple([text("plain"), plain.clone()]));
            }
            world.call(&world.look_up("gateway.run_busy:logger").await?, "warning", Args::new([text("busy_policy=%s for /%s has no mid-run handler — falling back to busy-reject"), policy.clone(), world.get(&cmd_def, "name").await?])).await?;
        }
        Ok(Val::tuple([text("reject"), Val::None]))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_queue_command`
fn gateway_busy_session_mixin_busy_queue_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let quick_key = locals.take("quick_key");
        let source = locals.take("source");
        let queued_text = world
            .call(
                &world
                    .call(&event, "get_command_args", Args::default())
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let has_media = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([event.clone(), text("media_urls"), Val::None]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&queued_text).await? && !world.is_true(&has_media).await? {
            return call(
                world,
                "gateway.run_busy:t",
                Args::new([text("gateway.queue.usage")]),
            )
            .await;
        }
        world
            .wait(call(world, "gateway.run_busy:_busy_accepted", Args::default()).await?)
            .await?;
        let adapter = world
            .call(&this, "_delivery_adapter_for", Args::new([source.clone()]))
            .await?;
        if world.is_true(&adapter).await? {
            let queued = world
                .call(
                    &this,
                    "_queued_turn_event",
                    Args::new([event.clone(), queued_text.clone(), has_media.clone()]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_queue_command_turn",
                                    Args::new([
                                        quick_key.clone(),
                                        event.clone(),
                                        queued.clone(),
                                        adapter.clone(),
                                        call(
                                            world,
                                            "gateway.run_busy:t",
                                            Args::new([text("gateway.queue.queued")]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
        }
        let depth = world
            .call(
                &this,
                "_queue_depth",
                Args::new([quick_key.clone()]).with("adapter", adapter.clone()),
            )
            .await?;
        op(
            world,
            Op::Add,
            &call(
                world,
                "gateway.run_busy:t",
                Args::new([text("gateway.queue.queued")]),
            )
            .await?,
            &if ordered(world, &depth, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
                call(
                    world,
                    "gateway.run_busy:t",
                    Args::new([text("gateway.queue.queued_depth")]).with("depth", depth.clone()),
                )
                .await?
            } else {
                text("")
            },
        )
        .await
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._queued_turn_event`
fn gateway_busy_session_mixin_queued_turn_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let text_ = locals.take("text");
        let has_media = locals.take("has_media");
        call(
            world,
            "gateway.run_busy:MessageEvent",
            Args::default()
                .with("text", text_.clone())
                .with(
                    "message_type",
                    if world.is_true(&has_media).await? {
                        world.get(&event, "message_type").await?
                    } else {
                        world
                            .get(
                                &world.look_up("gateway.run_busy:MessageType").await?,
                                "TEXT",
                            )
                            .await?
                    },
                )
                .with("source", world.get(&event, "source").await?)
                .with("raw_message", world.get(&event, "raw_message").await?)
                .with("message_id", world.get(&event, "message_id").await?)
                .with(
                    "media_urls",
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_1 = call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("media_urls"), list(vec![])]),
                            )
                            .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "media_types",
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_2 = call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("media_types"), list(vec![])]),
                            )
                            .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "media_text_inlined",
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_3 = call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    event.clone(),
                                    text("media_text_inlined"),
                                    list(vec![]),
                                ]),
                            )
                            .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "media_filenames",
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_4 = call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("media_filenames"), list(vec![])]),
                            )
                            .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "reply_to_message_id",
                    world.get(&event, "reply_to_message_id").await?,
                )
                .with("reply_to_text", world.get(&event, "reply_to_text").await?)
                .with(
                    "reply_to_author_id",
                    world.get(&event, "reply_to_author_id").await?,
                )
                .with(
                    "reply_to_author_name",
                    world.get(&event, "reply_to_author_name").await?,
                )
                .with(
                    "reply_to_is_own_message",
                    world.get(&event, "reply_to_is_own_message").await?,
                )
                .with("auto_skill", world.get(&event, "auto_skill").await?)
                .with("channel_prompt", world.get(&event, "channel_prompt").await?)
                .with(
                    "channel_context",
                    world.get(&event, "channel_context").await?,
                )
                .with("internal", world.get(&event, "internal").await?)
                .with("timestamp", world.get(&event, "timestamp").await?)
                .with("edit_revision", world.get(&event, "edit_revision").await?),
        )
        .await
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._as_fifo_turn`
fn gateway_busy_session_mixin_as_fifo_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let stop_epoch = locals.take("stop_epoch");
        if equal(
            world,
            &world.get(&event, "message_type").await?,
            &world
                .get(
                    &world.look_up("gateway.run_busy:MessageType").await?,
                    "COMMAND",
                )
                .await?,
        )
        .await?
        {
            world
                .set(
                    &event,
                    "message_type",
                    world
                        .get(
                            &world.look_up("gateway.run_busy:MessageType").await?,
                            "TEXT",
                        )
                        .await?,
                )
                .await?;
        }
        let [part_1, part_2] =
            unpack(world, &Val::tuple([Val::Bool(true), stop_epoch.clone()])).await?;
        world.set(&event, "_fifo_only", part_1).await?;
        world.set(&event, "_stop_epoch", part_2).await?;
        Ok(event.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._queue_command_turn`
fn gateway_busy_session_mixin_queue_command_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let command = locals.take("command");
        let event = locals.take("event");
        let adapter = locals.take("adapter");
        let ack = locals.take("ack");
        let stop_epoch = locals.take("stop_epoch");
        world.set(&event, "_mute_exempt", Val::Bool(true)).await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_command_turn_admitted",
                        Args::new([event.clone(), session_key.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &this,
                    "_enqueue_fifo",
                    Args::new([session_key.clone(), event.clone(), adapter.clone()]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let dispatch_shared_busy = world
            .look_up("gateway.session_ingress:dispatch_shared_busy")
            .await?;
        let carry_callback = world
            .look_up("gateway.session_ingress_context:carry_callback")
            .await?;
        world
            .call(
                &carry_callback,
                "__call__",
                Args::new([command.clone(), event.clone()]),
            )
            .await?;
        let epoch = if stop_epoch.is_none() {
            world
                .call(&this, "_route_stop_epoch", Args::new([session_key.clone()]))
                .await?
        } else {
            stop_epoch.clone()
        };
        if world.is_true(&ack).await? {
            world
                .set(
                    &event,
                    "_on_commit",
                    call(
                        world,
                        "functools:partial",
                        Args::new([
                            world.get(&this, "_send_after_commit").await?,
                            adapter.clone(),
                            event.clone(),
                            ack.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
        }
        world
            .wait(
                world
                    .call(
                        &dispatch_shared_busy,
                        "__call__",
                        Args::new([
                            adapter.clone(),
                            world
                                .call(
                                    &this,
                                    "_as_fifo_turn",
                                    Args::new([event.clone(), epoch.clone()]),
                                )
                                .await?,
                            session_key.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn`
fn gateway_busy_session_mixin_busy_skill_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let event = locals.shared("event");
        let source = locals.shared("source");
        let session_key = locals.shared("session_key");
        let adapter = locals.take("adapter");
        let active_authority = world
            .look_up("gateway.session_authorities:active_authority")
            .await?;
        let executing_admission = world
            .look_up("gateway.session_ingress:executing_admission")
            .await?;
        let is_gateway_known_command = world
            .look_up("hermes_cli.commands:is_gateway_known_command")
            .await?;
        let command = Shared::of(
            world
                .call(&event.get(), "get_command", Args::default())
                .await?,
        );
        if !world.is_true(&command.get()).await?
            || world
                .is_true(&world.get(&event.get(), "internal").await?)
                .await?
            || (world
                .call(&active_authority, "__call__", Args::new([this.get()]))
                .await?
                .is_none())
            || world
                .is_true(
                    &world
                        .call(&executing_admission, "get", Args::default())
                        .await?,
                )
                .await?
            || (!item(
                world,
                &world
                    .call(&this.get(), "_hm_quick_command", Args::new([command.get()]))
                    .await?,
                &Val::Int(1),
            )
            .await?
            .is_none())
            || world
                .is_true(
                    &world
                        .call(
                            &is_gateway_known_command,
                            "__call__",
                            Args::new([command.get()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let epoch_key = world
            .call(
                &this.get(),
                "_session_key_for_source",
                Args::new([source.get()]),
            )
            .await?;
        let epoch = world
            .call(
                &this.get(),
                "_route_stop_epoch",
                Args::new([epoch_key.clone()]),
            )
            .await?;
        let rewrite = world.closure(
            "gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn.<locals>.rewrite",
            &[],
            gateway_busy_session_mixin_busy_skill_turn_rewrite,
            vec![],
            &[
                ("command", &command),
                ("event", &event),
                ("self", &this),
                ("session_key", &session_key),
                ("source", &source),
            ],
        );
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    world
                        .call(
                            &this.get(),
                            "_run_in_executor_with_context",
                            Args::new([rewrite.clone()]),
                        )
                        .await?,
                )
                .await?,
        )
        .await?;
        let skill = part_1;
        let reply = part_2;
        if !world.is_true(&skill).await? || !reply.is_none() {
            return Ok(Val::tuple([skill.clone(), reply.clone()]));
        }
        if adapter.is_none() {
            return world
                .wait(
                    world
                        .call(
                            &this.get(),
                            "_admit_command_turn",
                            Args::new([
                                event.get(),
                                source.get(),
                                session_key.get(),
                                epoch.clone(),
                            ]),
                        )
                        .await?,
                )
                .await;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this.get(),
                        "_command_turn_admitted",
                        Args::new([event.get(), session_key.get()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_queue_command_turn",
                        Args::new([session_key.get(), event.get(), event.get(), adapter.clone()])
                            .with("stop_epoch", epoch.clone()),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::tuple([Val::Bool(true), Val::None]))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn.<locals>.rewrite`
fn gateway_busy_session_mixin_busy_skill_turn_rewrite(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.shared("command");
        let event = locals.shared("event");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let source = locals.shared("source");
        let resolve_bundle_command_key = world
            .look_up("agent.skill_bundles:resolve_bundle_command_key")
            .await?;
        let resolve_skill_command_key = world
            .look_up("agent.skill_commands:resolve_skill_command_key")
            .await?;
        if (world
            .call(
                &resolve_bundle_command_key,
                "__call__",
                Args::new([command.get()]),
            )
            .await?
            .is_none())
            && (world
                .call(
                    &resolve_skill_command_key,
                    "__call__",
                    Args::new([command.get()]),
                )
                .await?
                .is_none())
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        Ok(Val::tuple([
            Val::Bool(true),
            world
                .call(
                    &this.get(),
                    "_hm_skill_slash_rewrite",
                    Args::new([event.get(), source.get(), session_key.get(), command.get()]),
                )
                .await?,
        ]))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._busy_loop_command`
fn gateway_busy_session_mixin_busy_loop_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let loop_arg = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(&event, "get_command_args", Args::default())
                                .await?;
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
        if !world.is_true(&loop_arg).await?
            || (contains(
                world,
                &set(
                    world,
                    vec![
                        text("status"),
                        text("pause"),
                        text("resume"),
                        text("stop"),
                        text("clear"),
                        text("cancel"),
                        text("off"),
                        text("help"),
                        text("--help"),
                        text("-h"),
                    ],
                )
                .await?,
                &loop_arg,
            )
            .await?)
        {
            world
                .wait(call(world, "gateway.run_busy:_busy_accepted", Args::default()).await?)
                .await?;
            return world
                .wait(
                    world
                        .call(&this, "_handle_loop_command", Args::new([event.clone()]))
                        .await?,
                )
                .await;
        }
        call(
            world,
            "gateway.run_busy:t",
            Args::new([text("gateway.busy.reject_loop")]),
        )
        .await
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._same_chat_runs`
fn gateway_busy_session_mixin_same_chat_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let own_key = locals.take("own_key");
        let mut chat_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("chat_id"), Val::None]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&chat_id).await? {
            return Ok(list(vec![]));
        }
        if (equal(world, &world.get(&source, "chat_type").await?, &text("dm")).await?)
            && (equal(
                world,
                &world.get(&source, "platform").await?,
                &world
                    .get(
                        &world.look_up("gateway.run_busy:Platform").await?,
                        "WHATSAPP",
                    )
                    .await?,
            )
            .await?)
        {
            chat_id = {
                let first_2 = call(
                    world,
                    "gateway.run_busy:canonical_whatsapp_identifier",
                    Args::new([
                        chat_id.clone(),
                        call(
                            world,
                            "gateway.run_busy:receiving_bridge_home",
                            Args::new([source.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    chat_id.clone()
                }
            };
        }
        let namespace = world
            .call(
                &text(":"),
                "join",
                Args::new([item(
                    world,
                    &world
                        .call(&own_key, "split", Args::new([text(":"), Val::Int(2)]))
                        .await?,
                    &slice(world, Val::None, Val::Int(2), Val::None).await?,
                )
                .await?]),
            )
            .await?;
        let prefix = {
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &namespace, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &world.get(&source, "platform.value").await?, ' ', "").await?;
            shown_3.push_str(":");
            Val::from(shown_3)
        };
        let scope_id = {
            let first_4 = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_5 = call(
                        world,
                        "builtins:getattr",
                        Args::new([source.clone(), text("scope_id"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        };
        let runs = list(vec![]);
        let mut each_6 = Each::of(
            world,
            &world
                .call(&this, "_snapshot_running_agents", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let key = thing_7;
            if equal(world, &key, &own_key).await? {
                continue;
            }
            let parsed = call(
                world,
                "gateway.run_busy:_same_chat_key_slots",
                Args::new([key.clone()])
                    .with("prefix", prefix.clone())
                    .with("chat_id", chat_id.clone())
                    .with("scope_id", scope_id.clone()),
            )
            .await?;
            if !parsed.is_none() {
                world
                    .call(
                        &runs,
                        "append",
                        Args::new([Val::tuple([
                            key.clone(),
                            item(world, &parsed, &Val::Int(0)).await?,
                            item(world, &parsed, &Val::Int(1)).await?,
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(runs.clone())
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._sibling_thread_run_keys`
fn gateway_busy_session_mixin_sibling_thread_run_keys(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let runs = locals.take("runs");
        let thread_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("thread_id"), Val::None]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let chat_type = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([source.clone(), text("chat_type"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        if !world.is_true(&thread_id).await? || !world.is_true(&chat_type).await? {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &runs).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                let key = part_6;
                let key_chat_type = part_7;
                let tail = part_8;
                if !((equal(world, &key_chat_type, &chat_type).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "gateway.run_busy:_tail_has_slot",
                                Args::new([tail.clone(), thread_id.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_3.push(key.clone());
            }
            all_3
        }))
    })
}

/// `gateway.run_busy:GatewayBusySessionMixin._handle_suggestions_command`
fn gateway_busy_session_mixin_handle_suggestions_command(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let command_origin_for_source = world
            .look_up("gateway.run:_command_origin_for_source")
            .await?;
        let mut done_1 = block(async {
            let handle_suggestions_command = world
                .look_up("hermes_cli.suggestions_cmd:handle_suggestions_command")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &handle_suggestions_command,
                        "__call__",
                        Args::new([world
                            .call(
                                &{
                                    let first_2 = world
                                        .call(&event, "get_command_args", Args::default())
                                        .await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?])
                        .with(
                            "origin",
                            world
                                .call(
                                    &command_origin_for_source,
                                    "__call__",
                                    Args::new([world.get(&event, "source").await?]),
                                )
                                .await?,
                        )
                        .with("surface", text("gateway")),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.run_busy:logger").await?,
                            "debug",
                            Args::new([text("suggestions command failed: %s"), e.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "gateway.run_busy:t",
                            Args::new([text("gateway.suggestions.failed")])
                                .with("error", e.clone()),
                        )
                        .await?,
                    ));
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

/// `gateway.run_busy:GatewayBusySessionMixin._handle_blueprint_command`
fn gateway_busy_session_mixin_handle_blueprint_command(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let command_origin_for_source = world
            .look_up("gateway.run:_command_origin_for_source")
            .await?;
        let mut done_1 = block(async {
            let handle_blueprint_command = world
                .look_up("hermes_cli.blueprint_cmd:handle_blueprint_command")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &handle_blueprint_command,
                        "__call__",
                        Args::new([world
                            .call(
                                &{
                                    let first_2 = world
                                        .call(&event, "get_command_args", Args::default())
                                        .await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?])
                        .with(
                            "origin",
                            world
                                .call(
                                    &command_origin_for_source,
                                    "__call__",
                                    Args::new([world.get(&event, "source").await?]),
                                )
                                .await?,
                        )
                        .with("surface", text("gateway")),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.run_busy:logger").await?,
                            "debug",
                            Args::new([text("blueprint command failed: %s"), e.clone()]),
                        )
                        .await?;
                    let blueprintcommandresult = world
                        .look_up("hermes_cli.blueprint_cmd:BlueprintCommandResult")
                        .await?;
                    return Ok(Flow::Return(
                        world
                            .call(
                                &blueprintcommandresult,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "gateway.run_busy:t",
                                    Args::new([text("gateway.blueprint.failed")])
                                        .with("error", e.clone()),
                                )
                                .await?]),
                            )
                            .await?,
                    ));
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
        "gateway.run_busy:GatewayBusySessionMixin._enqueue_fifo",
        gateway_busy_session_mixin_enqueue_fifo
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._promote_queued_event",
        gateway_busy_session_mixin_promote_queued_event
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._requeue_event_at_front",
        gateway_busy_session_mixin_requeue_event_at_front
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._defer_past_exhaustion_reset",
        gateway_busy_session_mixin_defer_past_exhaustion_reset
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._take_steer_before_eviction",
        gateway_busy_session_mixin_take_steer_before_eviction
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._return_steer_on_receipt",
        gateway_busy_session_mixin_return_steer_on_receipt
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._discard_pending_command",
        gateway_busy_session_mixin_discard_pending_command
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._merge_leftover_steer",
        gateway_busy_session_mixin_merge_leftover_steer
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._follow_up_turn_scope",
        gateway_busy_session_mixin_follow_up_turn_scope
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._rotate_durable_active_turn",
        gateway_busy_session_mixin_rotate_durable_active_turn
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._private_turn_may_start",
        gateway_busy_session_mixin_private_turn_may_start
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._rescue_orphaned_overflow",
        gateway_busy_session_mixin_rescue_orphaned_overflow
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._clear_goal_pending_continuations",
        gateway_busy_session_mixin_clear_goal_pending_continuations
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._agent_has_active_subagents",
        gateway_busy_session_mixin_agent_has_active_subagents
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._steer_active_subagents",
        gateway_busy_session_mixin_steer_active_subagents
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._lookup_session_id_under_store_lock",
        gateway_busy_session_mixin_lookup_session_id_under_store_lock
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_or_replace_pending_event",
        gateway_busy_session_mixin_queue_or_replace_pending_event
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._prepare_busy_steer_text",
        gateway_busy_session_mixin_prepare_busy_steer_text
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._steer_text_with_origin",
        gateway_busy_session_mixin_steer_text_with_origin
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._route_plaintext_approval_while_busy",
        gateway_busy_session_mixin_route_plaintext_approval_while_busy
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._resolve_busy_steer_or_redirect",
        gateway_busy_session_mixin_resolve_busy_steer_or_redirect
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._redirect_active_turn",
        gateway_busy_session_mixin_redirect_active_turn
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._interrupt_running_agent_for_busy_event",
        gateway_busy_session_mixin_interrupt_running_agent_for_busy_event
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_steer_ack_enabled",
        gateway_busy_session_mixin_busy_steer_ack_enabled
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_active_session_busy_message",
        gateway_busy_session_mixin_handle_active_session_busy_message
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_interrupt_and_ack",
        gateway_busy_session_mixin_busy_interrupt_and_ack
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._command_handler_table",
        gateway_busy_session_mixin_command_handler_table
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_slash_route",
        gateway_busy_session_mixin_busy_slash_route
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_queue_command",
        gateway_busy_session_mixin_busy_queue_command
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._queued_turn_event",
        gateway_busy_session_mixin_queued_turn_event
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._as_fifo_turn",
        gateway_busy_session_mixin_as_fifo_turn
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_command_turn",
        gateway_busy_session_mixin_queue_command_turn
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn",
        gateway_busy_session_mixin_busy_skill_turn
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_loop_command",
        gateway_busy_session_mixin_busy_loop_command
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._same_chat_runs",
        gateway_busy_session_mixin_same_chat_runs
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._sibling_thread_run_keys",
        gateway_busy_session_mixin_sibling_thread_run_keys
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_suggestions_command",
        gateway_busy_session_mixin_handle_suggestions_command
    ),
    code!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_blueprint_command",
        gateway_busy_session_mixin_handle_blueprint_command
    ),
];
