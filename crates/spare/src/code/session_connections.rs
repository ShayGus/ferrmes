//! `gateway.session_connections` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_connections:ConnectorRefusal.__init__`
fn connector_refusal_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let code_ = locals.take("code");
        let reason = locals.take("reason");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("gateway.session_connections:ConnectorRefusal"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([call(world, "builtins:str", Args::new([reason.clone()])).await?])
                    .with("detail", message.clone()),
            )
            .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([code_.clone(), message.clone()])).await?;
        world.set(&this, "wire_code", part_1).await?;
        world.set(&this, "wire_message", part_2).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_connections:handlers`
fn handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.look_up("gateway.session_connections:METHODS").await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let method = thing_3;
                new_1.put(
                    method.clone(),
                    call(
                        world,
                        "gateway.session_connections:partial",
                        Args::new([
                            world.look_up("gateway.session_connections:_handle").await?,
                            connection.clone(),
                            method.clone(),
                        ]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `gateway.session_connections:_view`
fn view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let connector_ui_payload = world
            .look_up("tui_gateway.connector_payload:connector_ui_payload")
            .await?;
        let snapshot = world.call(&operation, "snapshot", Args::default()).await?;
        world
            .call(
                &connector_ui_payload,
                "__call__",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.all(&snapshot, world).await?;
                    new_1.put(
                        text("settled"),
                        Val::Bool(
                            !world
                                .call(&snapshot, "get", Args::new([text("settled_at")]))
                                .await?
                                .is_none(),
                        ),
                    );
                    new_1.done()
                }]),
            )
            .await
    })
}

/// `gateway.session_connections:_handle`
fn handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let method = locals.take("method");
        let params = locals.take("params");
        let authorize = world
            .look_up("gateway.session_busy_controls:authorize")
            .await?;
        let sessionref = world.look_up("gateway.session_contract:SessionRef").await?;
        let live = world.look_up("tools.connectors.live").await?;
        let refusals = world.look_up("tui_gateway.connector_refusals").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "gateway.session_connections:_request",
                Args::new([method.clone(), params.clone()]),
            )
            .await?,
        )
        .await?;
        let request = part_1;
        let answer = part_2;
        let authority = world.get(&connection, "authority").await?;
        let ref_ = world
            .call(
                &sessionref,
                "__call__",
                Args::new([
                    world.get(&authority, "profile_id").await?,
                    world.get(&request, "owner.session_id").await?,
                ]),
            )
            .await?;
        world
            .call(
                &authorize,
                "__call__",
                Args::new([
                    connection.clone(),
                    ref_.clone(),
                    params.clone(),
                    if equal(world, &method, &text("connectors.operation.status")).await? {
                        text("session:read")
                    } else {
                        text("session:control")
                    },
                ]),
            )
            .await?;
        if !contains(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_connections:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        let route = world
            .get(
                &item(
                    world,
                    &world.get(&authority, "sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                "route",
            )
            .await?;
        let mut operation = Val::None;
        if equal(world, &method, &text("connectors.connect")).await? {
            operation = world
                .call(
                    &live,
                    "current",
                    Args::new([route.clone()])
                        .with("profile_home", world.get(&authority, "profile_id").await?),
                )
                .await?;
        } else {
            operation = world
                .call(
                    &live,
                    "get",
                    Args::new([route.clone(), world.get(&request, "op_id").await?])
                        .with("profile_home", world.get(&authority, "profile_id").await?),
                )
                .await?;
        }
        if operation.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_connections:ConnectorRefusal",
                    Args::default()
                        .all(&world.get(&refusals, "UNKNOWN_OPERATION").await?, world)
                        .await?,
                )
                .await?,
            )
            .await);
        }
        if equal(world, &method, &text("connectors.operation.status")).await? {
            return call(
                world,
                "gateway.session_connections:_view",
                Args::new([operation.clone()]),
            )
            .await;
        }
        if equal(world, &method, &text("connectors.operation.wake")).await? {
            world
                .call(
                    &world.get(&operation, "wake").await?,
                    "set",
                    Args::default(),
                )
                .await?;
            return Ok({
                let new_3 = NewDict::default();
                new_3.put(text("status"), text("ok"));
                new_3.done()
            });
        }
        if equal(world, &method, &text("connection.respond")).await? {
            return world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world
                                .look_up("gateway.session_connections:_respond")
                                .await?,
                            operation.clone(),
                            answer.clone(),
                        ]),
                    )
                    .await?,
                )
                .await;
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.look_up("gateway.session_connections:_retry").await?,
                        authority.clone(),
                        ref_.clone(),
                        operation.clone(),
                        request.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_connections:_retry`
fn retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let operation = locals.take("operation");
        let request = locals.take("request");
        let run = world.look_up("tools.connectors.run").await?;
        let gatewayautherror = world
            .look_up("tools.connectors.gateway.errors:GatewayAuthError")
            .await?;
        let invalid_params = world
            .look_up("tui_gateway.connector_refusals:INVALID_PARAMS")
            .await?;
        let reissue_refusals = world
            .look_up("tui_gateway.connector_refusals:REISSUE_REFUSALS")
            .await?;
        let reissue_refused = world
            .look_up("tui_gateway.connector_refusals:REISSUE_REFUSED")
            .await?;
        let request_failed = world
            .look_up("tui_gateway.connector_refusals:REQUEST_FAILED")
            .await?;
        let unknown_target_refusal = world
            .look_up("tui_gateway.connector_refusals:UNKNOWN_TARGET_REFUSAL")
            .await?;
        let auth_refusal = world
            .look_up("tui_gateway.connector_refusals:auth_refusal")
            .await?;
        if !(world
            .is_true(&world.get(&request, "reconnect").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_connections:ConnectorRefusal",
                    Args::default().all(&invalid_params, world).await?,
                )
                .await?,
            )
            .await);
        }
        let mut target = Val::None;
        let mut each_1 = Each::of(world, &world.get(&request, "connectors").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            target = world
                .call(&operation, "target", Args::new([name.clone()]))
                .await?;
            if !target.is_none()
                && (((!world.get(&request, "alias").await?.is_none())
                    && (!equal(
                        world,
                        &world.get(&target, "alias").await?,
                        &world.get(&request, "alias").await?,
                    )
                    .await?))
                    || (!contains(
                        world,
                        &Val::tuple([
                            Val::None,
                            world.get(&target, "repair_id").await?,
                            world.get(&target, "connection_id").await?,
                        ]),
                        &world.get(&request, "connection_id").await?,
                    )
                    .await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_connections:ConnectorRefusal",
                        Args::default().all(&unknown_target_refusal, world).await?,
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut reason = Val::None;
        let scope_3 = call(
            world,
            "gateway.session_connections:_session_context",
            Args::new([authority.clone(), ref_.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let is_non_hosted = {
                let first_9 = call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&request, "connectors").await?]),
                )
                .await?;
                if world.is_true(&first_9).await? {
                    Val::Bool({
                        let mut found_5 = true;
                        let mut each_7 =
                            Each::of(world, &world.get(&request, "connectors").await?).await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let name_2 = thing_8;
                            if !((!{
                                target = world
                                    .call(&operation, "target", Args::new([name_2.clone()]))
                                    .await?;
                                target.clone()
                            }
                            .is_none())
                                && (!equal(
                                    world,
                                    &world.get(&target, "kind").await?,
                                    &text("connector"),
                                )
                                .await?))
                            {
                                found_5 = false;
                                break 'search_6;
                            }
                        }
                        found_5
                    })
                } else {
                    first_9
                }
            };
            call(
                world,
                "gateway.session_connections:_require_connectors",
                Args::new([authority.clone(), ref_.clone()]).with(
                    "require_hosted",
                    Val::Bool(!world.is_true(&is_non_hosted).await?),
                ),
            )
            .await?;
            let mut done_10 = block(async {
                reason = world
                    .call(
                        &run,
                        "reissue",
                        Args::new([operation.clone(), world.get(&request, "connectors").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &world
                        .look_up("gateway.session_connections:AuthorityRefusal")
                        .await?,
                )
                .await?
                {
                    done_10 = block(async {
                        return Err(error_11.clone());
                    })
                    .await;
                } else if takes(world, &error_11, &gatewayautherror).await? {
                    let exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_connections:ConnectorRefusal",
                                Args::default()
                                    .all(
                                        &world
                                            .call(
                                                &auth_refusal,
                                                "__call__",
                                                Args::new([exc.clone()]),
                                            )
                                            .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                } else if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_connections:ConnectorRefusal",
                                Args::default().all(&request_failed, world).await?,
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !reason.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_connections:ConnectorRefusal",
                    Args::default()
                        .all(
                            &world
                                .call(
                                    &reissue_refusals,
                                    "get",
                                    Args::new([reason.clone(), reissue_refused.clone()]),
                                )
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_connections:_view",
            Args::new([operation.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_connections:ConnectorRefusal.__init__",
        connector_refusal_init
    ),
    code!("gateway.session_connections:handlers", handlers),
    code!("gateway.session_connections:_view", view),
    code!("gateway.session_connections:_handle", handle),
    code!("gateway.session_connections:_retry", retry),
];
