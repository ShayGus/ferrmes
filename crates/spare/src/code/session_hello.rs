//! `gateway.session_hello` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_hello:_ClientWireRefusal.__init__`
fn client_wire_refusal_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let code_ = locals.take("code");
        let message = locals.take("message");
        let field = locals.take("field");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("gateway.session_hello:_ClientWireRefusal"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("invalid_params")])
                    .with("field", field.clone())
                    .with("detail", message.clone()),
            )
            .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([code_.clone(), message.clone()])).await?;
        world.set(&this, "wire_code", part_1).await?;
        world.set(&this, "wire_message", part_2).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_hello:_require_interactive`
fn require_interactive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let method = locals.take("method");
        let legacy_fallback_allowed = world
            .look_up("tui_gateway.ws_legacy_fallback:legacy_fallback_allowed")
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &legacy_fallback_allowed,
                        "__call__",
                        Args::new([world.get(&connection, "actor").await?, method.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_hello:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `gateway.session_hello:capabilities`
fn capabilities(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        let clientcapabilitiesrefused = world
            .look_up("tui_gateway.connection_capabilities:ClientCapabilitiesRefused")
            .await?;
        call(
            world,
            "gateway.session_hello:_require_interactive",
            Args::new([connection.clone(), text("client.capabilities")]),
        )
        .await?;
        call(
            world,
            "gateway.session_hello:_check_known_keys",
            Args::new([text("client.capabilities"), params.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_hello:_apply_capabilities_async",
                            Args::new([world.get(&connection, "transport").await?, params.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &clientcapabilitiesrefused).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_hello:_ClientWireRefusal",
                            Args::new([
                                Val::Int(4001),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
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
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_hello:activity`
fn activity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        let report = world.look_up("gateway.session_presence:report").await?;
        call(
            world,
            "gateway.session_hello:_require_interactive",
            Args::new([connection.clone(), text("client.activity")]),
        )
        .await?;
        call(
            world,
            "gateway.session_hello:_check_known_keys",
            Args::new([text("client.activity"), params.clone()]),
        )
        .await?;
        let mut problem = Val::None;
        if world
            .is_true(&{
                problem = world
                    .call(
                        &report,
                        "__call__",
                        Args::new([world.get(&connection, "transport").await?, params.clone()]),
                    )
                    .await?;
                problem.clone()
            })
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_hello:_ClientWireRefusal",
                    Args::new([Val::Int(4001), problem.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(NewDict::default().done())
    })
}

/// `gateway.session_hello:hello`
fn hello(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        let clientcapabilitiesrefused = world
            .look_up("tui_gateway.connection_capabilities:ClientCapabilitiesRefused")
            .await?;
        let max_hello_sessions = world
            .look_up("tui_gateway.contracts.canonical_hello:MAX_HELLO_SESSIONS")
            .await?;
        let raw_caps = world
            .call(&params, "get", Args::new([text("capabilities")]))
            .await?;
        if !raw_caps.is_none()
            && !(world
                .is_instance(&raw_caps, &world.name("builtins:dict")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_hello:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", text("capabilities")),
                )
                .await?,
            )
            .await);
        }
        let watermarks = call(
            world,
            "gateway.session_hello:_validated_map",
            Args::new([
                world
                    .call(&params, "get", Args::new([text("watermarks")]))
                    .await?,
                text("watermarks"),
                max_hello_sessions.clone(),
            ]),
        )
        .await?;
        let epochs = call(
            world,
            "gateway.session_hello:_validated_map",
            Args::new([
                world
                    .call(&params, "get", Args::new([text("session_epochs")]))
                    .await?,
                text("session_epochs"),
                max_hello_sessions.clone(),
            ]),
        )
        .await?;
        let profiles = call(
            world,
            "gateway.session_hello:_validated_map",
            Args::new([
                world
                    .call(&params, "get", Args::new([text("session_profiles")]))
                    .await?,
                text("session_profiles"),
                max_hello_sessions.clone(),
            ]),
        )
        .await?;
        let mut capabilities = Val::None;
        let mut done_1 = block(async {
            capabilities = world
                .wait(
                    call(
                        world,
                        "gateway.session_hello:_apply_capabilities_async",
                        Args::new([world.get(&connection, "transport").await?, {
                            let first_2 = raw_caps.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        }]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &clientcapabilitiesrefused).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_hello:AuthorityRefusal",
                            Args::new([text("invalid_params")])
                                .with("field", text("capabilities.client"))
                                .with("detail", world.get(&exc, "problem").await?),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &Val::tuple([
                list(vec![]),
                list(vec![]),
                call(world, "builtins:set", Args::default()).await?,
            ]),
        )
        .await?;
        let replay = part_4;
        let open_requests = part_5;
        let seen = part_6;
        let mut request = Val::None;
        let mut key = Val::None;
        let mut each_7 = Each::of(
            world,
            &world.call(&watermarks, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let session_id = part_9;
            let last_seen = part_10;
            let [part_11, part_12] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "gateway.session_hello:_session_replay",
                            Args::new([
                                connection.clone(),
                                session_id.clone(),
                                last_seen.clone(),
                                world
                                    .call(&epochs, "get", Args::new([session_id.clone()]))
                                    .await?,
                                world
                                    .call(&profiles, "get", Args::new([session_id.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            let entry = part_11;
            let waiting = part_12;
            world
                .call(&replay, "append", Args::new([entry.clone()]))
                .await?;
            let mut each_13 = Each::of(world, &waiting).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                request = thing_14;
                key = call(
                    world,
                    "builtins:str",
                    Args::new([world.call(&request, "get", Args::new([text("id")])).await?]),
                )
                .await?;
                if contains(world, &seen, &key).await? {
                    continue;
                }
                world.call(&seen, "add", Args::new([key.clone()])).await?;
                world
                    .call(&open_requests, "append", Args::new([request.clone()]))
                    .await?;
            }
        }
        Ok({
            let new_15 = NewDict::default();
            new_15.put(text("capabilities_result"), capabilities.clone());
            new_15.put(
                text("skin_etag"),
                call(
                    world,
                    "gateway.session_hello:_skin_etag",
                    Args::new([connection.clone()]),
                )
                .await?,
            );
            new_15.put(text("per_session_replay"), replay.clone());
            new_15.put(text("open_requests"), open_requests.clone());
            new_15.done()
        })
    })
}

/// `gateway.session_hello:_validated_map`
fn validated_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field = locals.take("field");
        let limit = locals.take("limit");
        if value.is_none() {
            return Ok(NewDict::default().done());
        }
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_hello:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", field.clone()),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_hello:_ClientWireRefusal.__init__",
        client_wire_refusal_init
    ),
    code!(
        "gateway.session_hello:_require_interactive",
        require_interactive
    ),
    code!("gateway.session_hello:capabilities", capabilities),
    code!("gateway.session_hello:activity", activity),
    code!("gateway.session_hello:hello", hello),
    code!("gateway.session_hello:_validated_map", validated_map),
];
