//! `hermes_cli.gateway_client` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_client:gateway_ws_target`
fn gateway_ws_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let ticket = locals.take("ticket");
        let url = op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .call(
                            &world.get(&endpoint, "api_origin").await?,
                            "replace",
                            Args::new([text("https:"), text("wss:")]),
                        )
                        .await?,
                    "replace",
                    Args::new([text("http:"), text("ws:")]),
                )
                .await?,
            &text("/api/ws"),
        )
        .await?;
        Ok(Val::tuple([
            url.clone(),
            list(vec![
                world
                    .look_up("hermes_cli.gateway_client:GATEWAY_WS_PROTOCOL")
                    .await?,
                op(
                    world,
                    Op::Add,
                    &world
                        .look_up("hermes_cli.gateway_client:GATEWAY_WS_TICKET_PREFIX")
                        .await?,
                    &ticket,
                )
                .await?,
            ]),
        ]))
    })
}

/// `hermes_cli.gateway_client:gateway_owner_keepalive`
fn gateway_owner_keepalive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let is_loopback_host = world.look_up("agent.proxy_bypass:is_loopback_host").await?;
        let host = world
            .call(
                &{
                    let first_1 = world
                        .get(
                            &call(
                                world,
                                "hermes_cli.gateway_client:urlsplit",
                                Args::new([url.clone()]),
                            )
                            .await?,
                            "hostname",
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "removesuffix",
                Args::new([text(".")]),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&is_loopback_host, "__call__", Args::new([host.clone()]))
                        .await?,
                )
                .await?
            {
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("ping_interval"), Val::None);
                    new_2.put(text("ping_timeout"), Val::None);
                    new_2.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.gateway_client:GatewayRPCError.__init__`
fn gateway_rpcerror_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let code_ = locals.take("code");
        let data = locals.take("data");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_client:GatewayRPCError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([reason.clone()]),
            )
            .await?;
        world.set(&this, "code", code_.clone()).await?;
        world
            .set(&this, "data", {
                let first_1 = data.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            })
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:GatewayRPCError.unknown_method`
fn gateway_rpcerror_unknown_method(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            (equal(world, &world.get(&this, "code").await?, &Val::Int(-32_601)).await?)
                || (equal(
                    world,
                    &call(world, "builtins:str", Args::new([this.clone()])).await?,
                    &text("unknown_method"),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.gateway_client:_bounded_reason`
fn bounded_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(&value, "replace", Args::new([text("_"), text("")]))
                                    .await?,
                                "isalnum",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([value.clone()])).await?,
                    &Val::Int(80),
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_client:_bounded_error_data`
fn bounded_error_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let scalar = world.closure(
            "hermes_cli.gateway_client:_bounded_error_data.<locals>.scalar",
            &[],
            bounded_error_data_scalar,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[],
        );
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let out = NewDict::default().done();
        let mut each_1 =
            Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([out.clone()])).await?,
                &world
                    .look_up("hermes_cli.gateway_client:ERROR_DATA_ITEMS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
                || !(world
                    .is_instance(&key, &world.name("builtins:str")?)
                    .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([key.clone()])).await?,
                    &Val::Int(64),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&scalar, "__call__", Args::new([value.clone()]))
                        .await?,
                )
                .await?
            {
                put_item(world, &out, &key, value.clone()).await?;
            } else if world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([value.clone()])).await?,
                    &world
                        .look_up("hermes_cli.gateway_client:ERROR_DATA_ITEMS")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                && {
                    let mut found_5 = true;
                    let mut each_7 = Each::of(world, &value).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let item_ = thing_8;
                        if !(world
                            .is_true(
                                &world
                                    .call(&scalar, "__call__", Args::new([item_.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            found_5 = false;
                            break 'search_6;
                        }
                    }
                    found_5
                }
            {
                put_item(
                    world,
                    &out,
                    &key,
                    call(world, "builtins:list", Args::new([value.clone()])).await?,
                )
                .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.gateway_client:_bounded_error_data.<locals>.scalar`
fn bounded_error_data_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_3 = Val::Bool(value.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(
                        world
                            .is_instance(
                                &value,
                                &Val::tuple([
                                    world.name("builtins:bool")?,
                                    world.name("builtins:int")?,
                                ]),
                            )
                            .await?,
                    );
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                world
                                    .is_instance(&value, &world.name("builtins:str")?)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    ordered(
                                        world,
                                        &call(world, "builtins:len", Args::new([value.clone()]))
                                            .await?,
                                        &world
                                            .look_up("hermes_cli.gateway_client:ERROR_DATA_TEXT")
                                            .await?,
                                        std::cmp::Ordering::is_le,
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `hermes_cli.gateway_client:rpc_error`
fn rpc_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut error = locals.take("error");
        error = if world
            .is_instance(&error, &world.name("builtins:dict")?)
            .await?
        {
            error.clone()
        } else {
            NewDict::default().done()
        };
        let data = call(
            world,
            "hermes_cli.gateway_client:_bounded_error_data",
            Args::new([world.call(&error, "get", Args::new([text("data")])).await?]),
        )
        .await?;
        let code_ = world.call(&error, "get", Args::new([text("code")])).await?;
        let reason = {
            let first_1 = call(
                world,
                "hermes_cli.gateway_client:_bounded_reason",
                Args::new([world
                    .call(
                        &error,
                        "get",
                        Args::new([text("message"), text("request_failed")]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_client:_bounded_reason",
                    Args::new([world
                        .call(&data, "get", Args::new([text("reason")]))
                        .await?]),
                )
                .await?
            }
        };
        call(
            world,
            "hermes_cli.gateway_client:GatewayRPCError",
            Args::new([
                {
                    let first_2 = reason.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("request_failed")
                    }
                },
                if world
                    .is_instance(&code_, &world.name("builtins:int")?)
                    .await?
                    && !(world
                        .is_instance(&code_, &world.name("builtins:bool")?)
                        .await?)
                {
                    code_.clone()
                } else {
                    Val::None
                },
                data.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_client:GatewayUnavailableError.__init__`
fn gateway_unavailable_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let state = locals.take("state");
        let reason_code = locals.take("reason_code");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_client:GatewayUnavailableError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]),
            )
            .await?;
        let [part_1, part_2] =
            unpack(world, &Val::tuple([state.clone(), reason_code.clone()])).await?;
        world.set(&this, "state", part_1).await?;
        world.set(&this, "reason_code", part_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:EventQueue.__init__`
fn event_queue_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let maxsize = locals.take("maxsize");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_client:EventQueue"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([maxsize.clone()]),
            )
            .await?;
        world
            .set(
                &this,
                "overflow",
                call(world, "hermes_cli.gateway_client:deque", Args::default()).await?,
            )
            .await?;
        world.set(&this, "overflow_bytes", Val::Int(0)).await?;
        world
            .set(
                &this,
                "moved",
                call(world, "asyncio:Event", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:EventQueue._get`
fn event_queue_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_client:EventQueue"),
                        this.clone(),
                    ]),
                )
                .await?,
                "_get",
                Args::default(),
            )
            .await?;
        if world.is_true(&world.get(&this, "overflow").await?).await? {
            let [part_1, part_2] = unpack(
                world,
                &world
                    .call(
                        &world.get(&this, "overflow").await?,
                        "popleft",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            let size = part_1;
            let held = part_2;
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "overflow_bytes").await?,
                &size,
            )
            .await?;
            world.set(&own_3, "overflow_bytes", new).await?;
            world
                .call(
                    &call(
                        world,
                        "builtins:super",
                        Args::new([
                            world.class_value("hermes_cli.gateway_client:EventQueue"),
                            this.clone(),
                        ]),
                    )
                    .await?,
                    "_put",
                    Args::new([held.clone()]),
                )
                .await?;
        }
        world
            .call(&world.get(&this, "moved").await?, "set", Args::default())
            .await?;
        Ok(item_.clone())
    })
}

/// `hermes_cli.gateway_client:EventQueue.hold`
fn event_queue_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let size = locals.take("size");
        if !(world.is_true(&world.get(&this, "overflow").await?).await?) {
            let mut done_1 = block(async {
                world
                    .call(&this, "put_nowait", Args::new([item_.clone()]))
                    .await?;
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.look_up("asyncio:QueueFull").await?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "overflow").await?,
                "append",
                Args::new([Val::tuple([size.clone(), item_.clone()])]),
            )
            .await?;
        let own_3 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_3, "overflow_bytes").await?,
            &size,
        )
        .await?;
        world.set(&own_3, "overflow_bytes", new).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:put_behind`
fn put_behind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let item_ = locals.take("item");
        if world
            .is_instance(
                &events,
                &world
                    .look_up("hermes_cli.gateway_client:EventQueue")
                    .await?,
            )
            .await?
        {
            world
                .call(&events, "hold", Args::new([item_.clone()]))
                .await?;
        } else {
            world
                .call(&events, "put_nowait", Args::new([item_.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:cli_reply_surface`
fn cli_reply_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client = locals.take("client");
        Ok(
            if matches!(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        client.clone(),
                        text("reply_surface_supported"),
                        Val::Bool(false)
                    ])
                )
                .await?,
                Val::Bool(true)
            ) {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("surface"), text("cli"));
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.gateway_client:GatewayClient.__init__`
fn gateway_client_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let websocket = locals.take("websocket");
        world.set(&this, "websocket", websocket.clone()).await?;
        world
            .set(
                &this,
                "events",
                call(
                    world,
                    "hermes_cli.gateway_client:EventQueue",
                    Args::default().with("maxsize", Val::Int(4096)),
                )
                .await?,
            )
            .await?;
        world
            .set(&this, "reply_surface_supported", Val::Bool(false))
            .await?;
        world
            .set(&this, "pending", NewDict::default().done())
            .await?;
        world.set(&this, "sequence", Val::Int(0)).await?;
        world.set(&this, "reader", Val::None).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:GatewayClient._read_on`
fn gateway_client_read_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let events = world.get(&this, "events").await?;
        Ok({
            let first_7 = Val::Bool(
                !(world
                    .is_true(&world.get(&events, "overflow").await?)
                    .await?),
            );
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = Val::Bool(
                        ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&events, "overflow").await?]),
                            )
                            .await?,
                            &world
                                .look_up("hermes_cli.gateway_client:EVENT_OVERFLOW_FRAMES")
                                .await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?,
                    );
                    if world.is_true(&first_6).await? {
                        {
                            let first_5 = Val::Bool(
                                ordered(
                                    world,
                                    &world.get(&events, "overflow_bytes").await?,
                                    &world
                                        .look_up("hermes_cli.gateway_client:EVENT_OVERFLOW_BYTES")
                                        .await?,
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?,
                            );
                            if world.is_true(&first_5).await? {
                                Val::Bool({
                                    let mut found_1 = false;
                                    let mut each_3 = Each::of(
                                        world,
                                        &world
                                            .call(
                                                &world.get(&this, "pending").await?,
                                                "values",
                                                Args::default(),
                                            )
                                            .await?,
                                    )
                                    .await?;
                                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                                        let future = thing_4;
                                        if (!(world
                                            .is_true(
                                                &world
                                                    .call(&future, "done", Args::default())
                                                    .await?,
                                            )
                                            .await?))
                                        {
                                            found_1 = true;
                                            break 'search_2;
                                        }
                                    }
                                    found_1
                                })
                            } else {
                                first_5
                            }
                        }
                    } else {
                        first_6
                    }
                }
            }
        })
    })
}

/// `hermes_cli.gateway_client:GatewayClient._deliver`
fn gateway_client_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let frame = locals.take("frame");
        let size = locals.take("size");
        let event = world
            .call(&frame, "get", Args::new([text("params")]))
            .await?;
        if (equal(
            world,
            &world
                .call(&frame, "get", Args::new([text("method")]))
                .await?,
            &text("event"),
        )
        .await?)
            && world
                .is_instance(&event, &world.name("builtins:dict")?)
                .await?
            && (equal(
                world,
                &world.call(&event, "get", Args::new([text("type")])).await?,
                &text("gateway.ready"),
            )
            .await?)
        {
            let payload = world
                .call(&event, "get", Args::new([text("payload")]))
                .await?;
            world
                .set(&this, "reply_surface_supported", {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&payload, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(matches!(
                            world
                                .call(&payload, "get", Args::new([text("reply_surface")]))
                                .await?,
                            Val::Bool(true)
                        ))
                    } else {
                        first_1
                    }
                })
                .await?;
        }
        world
            .call(
                &world.get(&this, "events").await?,
                "hold",
                Args::new([frame.clone(), size.clone()]),
            )
            .await?;
        if world
            .is_true(&world.call(&this, "_read_on", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let scope_2 = call(
            world,
            "asyncio:timeout",
            Args::new([world
                .look_up("hermes_cli.gateway_client:EVENT_STALL_TIMEOUT")
                .await?]),
        )
        .await?;
        enter_async(world, &scope_2).await?;
        let done_3 = block(async {
            while !(world
                .is_true(&world.call(&this, "_read_on", Args::default()).await?)
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "events.moved").await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                world
                    .wait(
                        world
                            .call(
                                &world.get(&this, "events.moved").await?,
                                "wait",
                                Args::default(),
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
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:GatewayClient.__aenter__`
fn gateway_client_aenter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "reader",
                call(
                    world,
                    "asyncio:create_task",
                    Args::new([world.call(&this, "_read", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
        Ok(this.clone())
    })
}

/// `hermes_cli.gateway_client:GatewayClient.__aexit__`
fn gateway_client_aexit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "reader").await?,
                "cancel",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "hermes_cli.gateway_client:suppress",
            Args::new([world.look_up("asyncio:CancelledError").await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.wait(world.get(&this, "reader").await?).await?;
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

/// `hermes_cli.gateway_client:GatewayClient._read`
fn gateway_client_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connectionclosed = world
            .look_up("websockets.exceptions:ConnectionClosed")
            .await?;
        let mut future = Val::None;
        let mut done_1 = block(async {
            let mut each_2 = Each::of_async(world, &world.get(&this, "websocket").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let raw = thing_3;
                let frame = call(world, "json:loads", Args::new([raw.clone()])).await?;
                future = world
                    .call(
                        &world.get(&this, "pending").await?,
                        "get",
                        Args::new([world.call(&frame, "get", Args::new([text("id")])).await?]),
                    )
                    .await?;
                if !future.is_none()
                    && !(world
                        .is_true(&world.call(&future, "done", Args::default()).await?)
                        .await?)
                {
                    if contains(world, &frame, &text("error")).await? {
                        world
                            .call(
                                &future,
                                "set_exception",
                                Args::new([call(
                                    world,
                                    "hermes_cli.gateway_client:rpc_error",
                                    Args::new([item(world, &frame, &text("error")).await?]),
                                )
                                .await?]),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &future,
                                "set_result",
                                Args::new([world
                                    .call(
                                        &frame,
                                        "get",
                                        Args::new([text("result"), NewDict::default().done()]),
                                    )
                                    .await?]),
                            )
                            .await?;
                    }
                } else if contains(world, &frame, &text("method")).await? {
                    world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_deliver",
                                    Args::new([
                                        frame.clone(),
                                        call(world, "builtins:len", Args::new([raw.clone()]))
                                            .await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    connectionclosed.clone(),
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TimeoutError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        let end_5 = block(async {
            let error = call(
                world,
                "hermes_cli.gateway_client:GatewayClientError",
                Args::new([world
                    .look_up("hermes_cli.gateway_client:DISCONNECTED")
                    .await?]),
            )
            .await?;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "pending").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                future = thing_7;
                if !(world
                    .is_true(&world.call(&future, "done", Args::default()).await?)
                    .await?)
                {
                    world
                        .call(&future, "set_exception", Args::new([error.clone()]))
                        .await?;
                }
            }
            if world
                .is_true(
                    &world
                        .call(&world.get(&this, "events").await?, "full", Args::default())
                        .await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&this, "events.overflow").await?)
                    .await?)
            {
                world
                    .call(
                        &world.get(&this, "events").await?,
                        "get_nowait",
                        Args::default(),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "events").await?,
                    "hold",
                    Args::new([error.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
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

/// `hermes_cli.gateway_client:GatewayClient.rpc`
fn gateway_client_rpc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let method = locals.take("method");
        let timeout = locals.take("_timeout");
        let params = locals.take("params");
        let state = world.look_up("websockets.protocol:State").await?;
        if (!is_same(
            &world.get(&this, "websocket.state").await?,
            &world.get(&state, "OPEN").await?,
        )) || ((!world.get(&this, "reader").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(&world.get(&this, "reader").await?, "done", Args::default())
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_client:GatewayClientError",
                    Args::new([world.look_up("hermes_cli.gateway_client:NOT_SENT").await?]),
                )
                .await?,
            )
            .await);
        }
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "sequence").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "sequence", new).await?;
        let rid = world.get(&this, "sequence").await?;
        let future = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "create_future",
                Args::default(),
            )
            .await?;
        let new_2 = future.clone();
        put_item(world, &world.get(&this, "pending").await?, &rid, new_2).await?;
        world
            .call(
                &world.get(&this, "events.moved").await?,
                "set",
                Args::default(),
            )
            .await?;
        let connectionclosed = world
            .look_up("websockets.exceptions:ConnectionClosed")
            .await?;
        let done_3 = block(async {
            let mut done_4 = block(async {
                world
                    .wait(
                        world
                            .call(
                                &world.get(&this, "websocket").await?,
                                "send",
                                Args::new([call(
                                    world,
                                    "json:dumps",
                                    Args::new([{
                                        let new_5 = NewDict::default();
                                        new_5.put(text("jsonrpc"), text("2.0"));
                                        new_5.put(text("id"), rid.clone());
                                        new_5.put(text("method"), method.clone());
                                        new_5.put(text("params"), params.clone());
                                        new_5.done()
                                    }]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([connectionclosed.clone(), world.name("builtins:OSError")?]),
                )
                .await?
                {
                    let exc = Val::from(error_6.clone());
                    done_4 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_client:GatewayClientError",
                                Args::new([world
                                    .look_up("hermes_cli.gateway_client:DISCONNECTED")
                                    .await?]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let budget = if timeout.is_none() {
                world
                    .look_up("hermes_cli.gateway_client:DEFAULT_RPC_TIMEOUT")
                    .await?
            } else {
                timeout.clone()
            };
            return Ok(Flow::Return(
                world
                    .wait(
                        call(
                            world,
                            "asyncio:wait_for",
                            Args::new([
                                future.clone(),
                                if equal(
                                    world,
                                    &budget,
                                    &call(world, "builtins:float", Args::new([text("inf")]))
                                        .await?,
                                )
                                .await?
                                {
                                    Val::None
                                } else {
                                    budget.clone()
                                },
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        let end_7 = block(async {
            world
                .call(
                    &world.get(&this, "pending").await?,
                    "pop",
                    Args::new([rid.clone(), Val::None]),
                )
                .await?;
            if world
                .is_true(&world.call(&future, "done", Args::default()).await?)
                .await?
                && !(world
                    .is_true(&world.call(&future, "cancelled", Args::default()).await?)
                    .await?)
            {
                world.call(&future, "exception", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:private_control_query`
fn private_control_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let request = locals.take("request");
        let timeout = locals.take("timeout");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let query_runtime_control = world
                .look_up("gateway.runtime_bootstrap_windows:query_runtime_control")
                .await?;
            return world
                .call(
                    &query_runtime_control,
                    "__call__",
                    Args::new([home.clone(), request.clone(), timeout.clone()]),
                )
                .await;
        }
        let connect_private = world
            .look_up("hermes_cli.gateway_runtime_discovery:connect_private")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let mut data = Val::None;
        let scope_1 = world
            .call(
                &connect_private,
                "__call__",
                Args::new([home.clone(), timeout.clone()]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let peer = entered_3;
            world
                .call(&peer, "sendall", Args::new([request.clone()]))
                .await?;
            data = call(world, "builtins:bytearray", Args::default()).await?;
            while !contains(world, &data, &Val::from(vec![10])).await? {
                let budget = op(
                    world,
                    Op::Sub,
                    &deadline,
                    &call(world, "time:monotonic", Args::default()).await?,
                )
                .await?;
                if ordered(world, &budget, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayControlInterrupted",
                            Args::new([text("Gateway bootstrap timed out")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(&peer, "settimeout", Args::new([budget.clone()]))
                    .await?;
                let chunk = world
                    .call(&peer, "recv", Args::new([Val::Int(4096)]))
                    .await?;
                if !world.is_true(&chunk).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayControlInterrupted",
                            Args::new([text("Invalid gateway bootstrap response")]),
                        )
                        .await?,
                    )
                    .await);
                }
                if ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                    )
                    .await?,
                    &Val::Int(65_536),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayClientError",
                            Args::new([text("Invalid gateway bootstrap response")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(&data, "extend", Args::new([chunk.clone()]))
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
        call(world, "builtins:bytes", Args::new([data.clone()])).await
    })
}

/// `hermes_cli.gateway_client:_session_ticket`
fn session_ticket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let endpoint = locals.take("endpoint");
        let purpose = locals.take("purpose");
        let scope = locals.take("scope");
        let subject = locals.take("subject");
        let refuse_restart_wait = locals.take("refuse_restart_wait");
        let via = locals.take("via");
        let control_home_for = world
            .look_up("hermes_cli.gateway_runtime:control_home_for")
            .await?;
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let identify_response = world
            .look_up("hermes_cli.gateway_runtime_discovery:_identify_response")
            .await?;
        home = world
            .call(
                &control_home_for,
                "__call__",
                Args::new([home.clone(), endpoint.clone()]),
            )
            .await?;
        let newer = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &if world.is_true(&refuse_restart_wait).await? {
                        {
                            let new_2 = NewDict::default();
                            new_2.put(text("restart_wait"), text("refuse"));
                            new_2.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1
                .all(
                    &if world.is_true(&via).await? {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("via"), via.clone());
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        };
        let params = {
            let new_4 = NewDict::default();
            new_4.put(
                text("profile_id"),
                world.get(&endpoint, "profile_id").await?,
            );
            new_4.put(
                text("instance_id"),
                world.get(&endpoint, "instance_id").await?,
            );
            new_4.put(text("purpose"), purpose.clone());
            new_4
                .all(
                    &if world.is_true(&scope).await? {
                        {
                            let new_5 = NewDict::default();
                            new_5.put(text("scope"), scope.clone());
                            new_5.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_4
                .all(
                    &if world.is_true(&subject).await? {
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("subject"), subject.clone());
                            new_6.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_4.all(&newer, world).await?;
            new_4.done()
        };
        let request = op(
            world,
            Op::Add,
            &world
                .call(
                    &call(
                        world,
                        "json:dumps",
                        Args::new([{
                            let new_7 = NewDict::default();
                            new_7.put(text("protocol"), Val::Int(1));
                            new_7.put(text("id"), Val::Int(1));
                            new_7.put(text("verb"), text("session-ticket"));
                            new_7.put(text("params"), params.clone());
                            new_7.done()
                        }]),
                    )
                    .await?,
                    "encode",
                    Args::default(),
                )
                .await?,
            &Val::from(vec![10]),
        )
        .await?;
        let mut answer = call(
            world,
            "hermes_cli.gateway_client:private_control_query",
            Args::new([home.clone(), request.clone()]),
        )
        .await?;
        let refused = if world.is_true(&newer).await? {
            call(
                world,
                "json:loads",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &answer,
                            "split",
                            Args::new([Val::from(vec![10]), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?]),
            )
            .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&refused, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world
                    .call(&refused, "get", Args::new([text("error")]))
                    .await?,
                &world
                    .look_up("hermes_cli.gateway_client:_UNKNOWN_TICKET_PARAMS")
                    .await?,
            )
            .await?)
        {
            let mut each_8 = Each::of(world, &newer).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let name = thing_9;
                remove_item(world, &params, &name).await?;
            }
            answer = call(
                world,
                "hermes_cli.gateway_client:private_control_query",
                Args::new([
                    home.clone(),
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &call(
                                    world,
                                    "json:dumps",
                                    Args::new([{
                                        let new_10 = NewDict::default();
                                        new_10.put(text("protocol"), Val::Int(1));
                                        new_10.put(text("id"), Val::Int(1));
                                        new_10.put(text("verb"), text("session-ticket"));
                                        new_10.put(text("params"), params.clone());
                                        new_10.done()
                                    }]),
                                )
                                .await?,
                                "encode",
                                Args::default(),
                            )
                            .await?,
                        &Val::from(vec![10]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        let reply = call(
            world,
            "json:loads",
            Args::new([item(
                world,
                &world
                    .call(
                        &answer,
                        "split",
                        Args::new([Val::from(vec![10]), Val::Int(1)]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await?;
        if world
            .is_instance(&reply, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world
                    .call(&reply, "get", Args::new([text("error")]))
                    .await?,
                &world
                    .look_up("hermes_cli.gateway_client:_BINDING_REJECTED")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &discoveryerror,
                        "__call__",
                        Args::new([text("ticket_binding_rejected")]),
                    )
                    .await?,
            )
            .await);
        }
        let grant = world
            .call(&identify_response, "__call__", Args::new([answer.clone()]))
            .await?;
        if {
            let mut found_11 = false;
            let mut each_13 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_15 = NewDict::default();
                            new_15.put(
                                text("profile_id"),
                                world.get(&endpoint, "profile_id").await?,
                            );
                            new_15.put(
                                text("instance_id"),
                                world.get(&endpoint, "instance_id").await?,
                            );
                            new_15.put(text("runtime_protocol"), Val::Int(1));
                            new_15.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_12: while let Some(thing_14) = each_13.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_14).await?;
                let k = part_16;
                let v = part_17;
                if (!equal(
                    world,
                    &world.call(&grant, "get", Args::new([k.clone()])).await?,
                    &v,
                )
                .await?)
                {
                    found_11 = true;
                    break 'search_12;
                }
            }
            found_11
        } || !(world
            .is_instance(
                &world
                    .call(&grant, "get", Args::new([text("ticket")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world
                .is_true(&item(world, &grant, &text("ticket")).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_client:GatewayClientError",
                    Args::new([text("Gateway bootstrap identity changed; retry launch")]),
                )
                .await?,
            )
            .await);
        }
        item(world, &grant, &text("ticket")).await
    })
}

/// `hermes_cli.gateway_client:outside_restart_wait`
fn outside_restart_wait(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_client:_REFUSE_RESTART_WAIT")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_client:_REFUSE_RESTART_WAIT")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_client:connect_gateway`
fn connect_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut endpoint = locals.take("endpoint");
        let subject = locals.take("subject");
        let max_size = locals.take("max_size");
        let mut sessions_only = locals.take("sessions_only");
        let connect = world.look_up("websockets.asyncio.client:connect").await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let attachable = world
            .look_up("hermes_cli.gateway_runtime:attachable")
            .await?;
        let ensure_gateway_runtime = world
            .look_up("hermes_cli.gateway_runtime:ensure_gateway_runtime")
            .await?;
        let gateway_profile_home = world
            .look_up("hermes_cli.gateway_runtime:gateway_profile_home")
            .await?;
        let run_elsewhere_verdict = world
            .look_up("hermes_cli.gateway_runtime:run_elsewhere_verdict")
            .await?;
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let remote = if !endpoint.is_none() {
            text("")
        } else {
            world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_TUI_GATEWAY_URL"), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        };
        let mut protocols = Val::None;
        let mut url = Val::None;
        let mut exc = Val::None;
        if !endpoint.is_none() {
            let ticket = world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world
                                .look_up("hermes_cli.gateway_client:_session_ticket")
                                .await?,
                            world
                                .call(
                                    &gateway_profile_home,
                                    "__call__",
                                    Args::new([world
                                        .call(&get_hermes_home, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?,
                            endpoint.clone(),
                        ])
                        .with("subject", subject.clone()),
                    )
                    .await?,
                )
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_client:gateway_ws_target",
                    Args::new([endpoint.clone(), ticket.clone()]),
                )
                .await?,
            )
            .await?;
            url = part_1;
            protocols = part_2;
        } else if world.is_true(&remote).await? {
            let parsed = call(
                world,
                "hermes_cli.gateway_client:urlsplit",
                Args::new([remote.clone()]),
            )
            .await?;
            if (!contains(
                world,
                &set(world, vec![text("ws"), text("wss")]).await?,
                &world.get(&parsed, "scheme").await?,
            )
            .await?)
                || !(world
                    .is_true(&world.get(&parsed, "hostname").await?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_client:GatewayClientError",
                        Args::new([text(
                            "Invalid explicit gateway WebSocket URL; no local fallback",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            url = remote.clone();
        } else {
            let refused = world
                .call(
                    &run_elsewhere_verdict,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            let home = world
                .call(
                    &gateway_profile_home,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            if sessions_only.is_none() {
                sessions_only = Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("HERMES_SINGLE_QUERY_SESSION")]),
                        )
                        .await?,
                        &text("1"),
                    )
                    .await?,
                );
            }
            let result = {
                let first_3 = refused.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    world
                        .wait(
                            call(
                                world,
                                "asyncio:to_thread",
                                Args::new([ensure_gateway_runtime.clone(), home.clone()])
                                    .with("idle_exit", Val::Bool(true))
                                    .with("sessions_only", sessions_only.clone()),
                            )
                            .await?,
                        )
                        .await?
                }
            };
            let mut detail = Val::None;
            if !(world
                .is_true(
                    &world
                        .call(&attachable, "__call__", Args::new([result.clone()]))
                        .await?,
                )
                .await?)
                || (world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.gateway_client:_REFUSE_RESTART_WAIT")
                                    .await?,
                                "get",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                    && (!equal(world, &world.get(&result, "state").await?, &text("ready")).await?))
            {
                detail = call(
                    world,
                    "builtins:getattr",
                    Args::new([result.clone(), text("detail"), Val::None]),
                )
                .await?;
                if (equal(
                    world,
                    &world.get(&result, "reason_code").await?,
                    &text("runtime_exited"),
                )
                .await?)
                    && world.is_true(&detail).await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayUnavailableError",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("Gateway could not start: ");
                                    shown_4 += &shown(world, &detail, ' ', "").await?;
                                    Val::from(shown_4)
                                },
                                world.get(&result, "state").await?,
                                world.get(&result, "reason_code").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                detail = if world.is_true(&detail).await? {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str(" (");
                        shown_5 += &shown(world, &detail, ' ', "").await?;
                        shown_5.push_str(")");
                        Val::from(shown_5)
                    }
                } else {
                    text("")
                };
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_client:GatewayUnavailableError",
                        Args::new([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("Gateway ");
                                shown_6 +=
                                    &shown(world, &world.get(&result, "state").await?, ' ', "")
                                        .await?;
                                shown_6.push_str(": ");
                                shown_6 += &shown(
                                    world,
                                    &{
                                        let first_7 = world.get(&result, "reason_code").await?;
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            text("not_ready")
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_6 += &shown(world, &detail, ' ', "").await?;
                                Val::from(shown_6)
                            },
                            world.get(&result, "state").await?,
                            world.get(&result, "reason_code").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            endpoint = world.get(&result, "endpoint").await?;
            let mut ticket = Val::None;
            let mut done_8 = block(async {
                let policy = if world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.gateway_client:_REFUSE_RESTART_WAIT")
                                    .await?,
                                "get",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    {
                        let new_9 = NewDict::default();
                        new_9.put(text("refuse_restart_wait"), Val::Bool(true));
                        new_9.done()
                    }
                } else {
                    NewDict::default().done()
                };
                ticket = world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world
                                    .look_up("hermes_cli.gateway_client:_session_ticket")
                                    .await?,
                                home.clone(),
                                endpoint.clone(),
                            ])
                            .all_named(&policy, world)
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_8 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &discoveryerror).await? {
                    exc = Val::from(error_10.clone());
                    done_8 = block(async {
                        detail = world
                            .call(&exc, "bounded_detail", Args::new([Val::Int(500)]))
                            .await?;
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_client:GatewayUnavailableError",
                                Args::new([
                                    op(
                                        world,
                                        Op::Add,
                                        &{
                                            let mut shown_11 = String::new();
                                            shown_11.push_str("Gateway inaccessible: ");
                                            shown_11 += &shown(
                                                world,
                                                &world.get(&exc, "reason").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_11)
                                        },
                                        &if world.is_true(&detail).await? {
                                            {
                                                let mut shown_12 = String::new();
                                                shown_12.push_str(" (");
                                                shown_12 += &shown(world, &detail, ' ', "").await?;
                                                shown_12.push_str(")");
                                                Val::from(shown_12)
                                            }
                                        } else {
                                            text("")
                                        },
                                    )
                                    .await?,
                                    text("inaccessible"),
                                    world.get(&exc, "reason").await?,
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let [part_13, part_14] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_client:gateway_ws_target",
                    Args::new([endpoint.clone(), ticket.clone()]),
                )
                .await?,
            )
            .await?;
            url = part_13;
            protocols = part_14;
        }
        let keepalive = if world.is_true(&remote).await? {
            NewDict::default().done()
        } else {
            call(
                world,
                "hermes_cli.gateway_client:gateway_owner_keepalive",
                Args::new([url.clone()]),
            )
            .await?
        };
        let mut done_15 = block(async {
            let scope_16 = world
                .call(
                    &connect,
                    "__call__",
                    Args::new([url.clone()])
                        .with("subprotocols", protocols.clone())
                        .with("open_timeout", Val::Int(10))
                        .with("max_size", max_size.clone())
                        .with("proxy", Val::None)
                        .all_named(&keepalive, world)
                        .await?,
                )
                .await?;
            let entered_18 = enter_async(world, &scope_16).await?;
            let done_17 = block(async {
                let ws = entered_18;
                if world.is_true(&protocols).await?
                    && (!equal(
                        world,
                        &world.get(&ws, "subprotocol").await?,
                        &world
                            .look_up("hermes_cli.gateway_client:GATEWAY_WS_PROTOCOL")
                            .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayClientError",
                            Args::new([text("Gateway protocol mismatch; update/restart required")]),
                        )
                        .await?,
                    )
                    .await);
                }
                let scope_19 = call(
                    world,
                    "hermes_cli.gateway_client:GatewayClient",
                    Args::new([ws.clone()]),
                )
                .await?;
                let entered_21 = enter_async(world, &scope_19).await?;
                let done_20 = block(async {
                    let client = entered_21;
                    locals.give(client.clone()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave_async(world, &scope_19, done_20).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave_async(world, &scope_16, done_17).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_22) = &done_15 {
            let error_22 = error_22.clone();
            if takes(
                world,
                &error_22,
                &world
                    .look_up("hermes_cli.gateway_client:GatewayClientError")
                    .await?,
            )
            .await?
            {
                done_15 = block(async {
                    return Err(error_22.clone());
                })
                .await;
            } else if takes(
                world,
                &error_22,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:TimeoutError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_22.clone());
                done_15 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_client:GatewayClientError",
                            Args::new([text("Gateway connection failed; no local fallback")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_15? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_client:gateway_ws_target",
        gateway_ws_target
    ),
    code!(
        "hermes_cli.gateway_client:gateway_owner_keepalive",
        gateway_owner_keepalive
    ),
    code!(
        "hermes_cli.gateway_client:GatewayRPCError.__init__",
        gateway_rpcerror_init
    ),
    code!(
        "hermes_cli.gateway_client:GatewayRPCError.unknown_method",
        gateway_rpcerror_unknown_method
    ),
    code!("hermes_cli.gateway_client:_bounded_reason", bounded_reason),
    code!(
        "hermes_cli.gateway_client:_bounded_error_data",
        bounded_error_data
    ),
    code!("hermes_cli.gateway_client:rpc_error", rpc_error),
    code!(
        "hermes_cli.gateway_client:GatewayUnavailableError.__init__",
        gateway_unavailable_error_init
    ),
    code!(
        "hermes_cli.gateway_client:EventQueue.__init__",
        event_queue_init
    ),
    code!("hermes_cli.gateway_client:EventQueue._get", event_queue_get),
    code!(
        "hermes_cli.gateway_client:EventQueue.hold",
        event_queue_hold
    ),
    code!("hermes_cli.gateway_client:put_behind", put_behind),
    code!(
        "hermes_cli.gateway_client:cli_reply_surface",
        cli_reply_surface
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient.__init__",
        gateway_client_init
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient._read_on",
        gateway_client_read_on
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient._deliver",
        gateway_client_deliver
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient.__aenter__",
        gateway_client_aenter
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient.__aexit__",
        gateway_client_aexit
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient._read",
        gateway_client_read
    ),
    code!(
        "hermes_cli.gateway_client:GatewayClient.rpc",
        gateway_client_rpc
    ),
    code!(
        "hermes_cli.gateway_client:private_control_query",
        private_control_query
    ),
    code!("hermes_cli.gateway_client:_session_ticket", session_ticket),
    code!(
        "hermes_cli.gateway_client:outside_restart_wait",
        outside_restart_wait
    ),
    code!("hermes_cli.gateway_client:connect_gateway", connect_gateway),
];
