//! `hermes_cli.gateway_runtime_attach` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_attach:windows_service_session`
fn windows_service_session(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let process_is_elevated = world.look_up("hermes_dir_acl:process_is_elevated").await?;
        let windows_session_id = world
            .look_up("hermes_platform.host:windows_session_id")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&windows_session_id, "__call__", Args::default())
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
                if world.is_true(&first_2).await? {
                    world
                        .call(&process_is_elevated, "__call__", Args::default())
                        .await?
                } else {
                    first_2
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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

/// `hermes_cli.gateway_runtime_attach:scrub_client_launch_env`
fn scrub_client_launch_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.gateway_runtime_attach:CLIENT_LAUNCH_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            call(world, "os:environ.pop", Args::new([key.clone(), Val::None])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_attach:TicketUnavailable.__init__`
fn ticket_unavailable_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let detail = locals.take("detail");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_runtime_attach:TicketUnavailable"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("ticket_unavailable: ");
                    shown_1 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let [part_2, part_3] = unpack(world, &Val::tuple([reason.clone(), detail.clone()])).await?;
        world.set(&this, "reason", part_2).await?;
        world.set(&this, "detail", part_3).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_attach:failure_message`
fn failure_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let head = {
            let mut shown_1 = String::new();
            shown_1.push_str("gateway ");
            shown_1 += &shown(world, &world.get(&receipt, "state").await?, ' ', "").await?;
            shown_1.push_str(": ");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = world.get(&receipt, "reason_code").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("not ready")
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let detail = world.get(&receipt, "detail").await?;
        if !world.is_true(&detail).await? {
            return Ok(head.clone());
        }
        if equal(
            world,
            &world.get(&receipt, "reason_code").await?,
            &text("runtime_exited"),
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &head, ' ', "").await?;
                shown_3.push_str("\n");
                shown_3 += &shown(world, &detail, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        let lines = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([detail.clone()])).await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let line = thing_6;
                if !(world
                    .is_true(&world.call(&line, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_4.push(world.call(&line, "strip", Args::default()).await?);
            }
            all_4
        });
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    all_7.push(head.clone());
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .iterator(&list({
                                        let mut all_8 = Vec::new();
                                        let mut each_9 = Each::of(world, &lines).await?;
                                        while let Some(thing_10) = each_9.next(world).await? {
                                            let line = thing_10;
                                            all_8.push({
                                                let mut shown_11 = String::new();
                                                shown_11.push_str("gateway ");
                                                shown_11 += &shown(
                                                    world,
                                                    &world.get(&receipt, "state").await?,
                                                    ' ',
                                                    "",
                                                )
                                                .await?;
                                                shown_11.push_str(": ");
                                                shown_11 += &shown(world, &line, ' ', "").await?;
                                                Val::from(shown_11)
                                            });
                                        }
                                        all_8
                                    }))
                                    .await?,
                            )
                            .await?,
                    );
                    all_7
                })]),
            )
            .await
    })
}

/// `hermes_cli.gateway_runtime_attach:attach_gateway`
fn attach_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let start = locals.take("start");
        let recover = locals.take("recover");
        let timeout = locals.take("timeout");
        let attachable = world
            .look_up("hermes_cli.gateway_runtime:attachable")
            .await?;
        let discover_gateway_endpoint = world
            .look_up("hermes_cli.gateway_runtime:discover_gateway_endpoint")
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
        let lock_decision = world
            .look_up("hermes_cli.gateway_lock_repair:lock_decision")
            .await?;
        let mut refused = Val::None;
        if !{
            refused = world
                .call(
                    &run_elsewhere_verdict,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            refused.clone()
        }
        .is_none()
        {
            return call(
                world,
                "hermes_cli.gateway_runtime_attach:GatewayAttach",
                Args::new([refused.clone()]),
            )
            .await;
        }
        let mut receipt = Val::None;
        let scope_1 = world
            .call(&lock_decision, "__call__", Args::new([home.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            home = world
                .call(&gateway_profile_home, "__call__", Args::new([home.clone()]))
                .await?;
            receipt = if world.is_true(&start).await? {
                world
                    .call(
                        &ensure_gateway_runtime,
                        "__call__",
                        Args::new([home.clone()])
                            .with("timeout", timeout.clone())
                            .with("idle_exit", Val::Bool(true)),
                    )
                    .await?
            } else {
                world
                    .call(
                        &discover_gateway_endpoint,
                        "__call__",
                        Args::new([home.clone()]).with(
                            "timeout",
                            call(
                                world,
                                "builtins:min",
                                Args::new([
                                    timeout.clone(),
                                    world
                                        .look_up(
                                            "hermes_cli.gateway_runtime_attach:DISCOVER_TIMEOUT",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        ),
                    )
                    .await?
            };
            if !world.is_true(&start).await?
                && world.is_true(&recover).await?
                && !(world
                    .is_true(
                        &world
                            .call(&attachable, "__call__", Args::new([receipt.clone()]))
                            .await?,
                    )
                    .await?)
            {
                receipt = world
                    .call(
                        &ensure_gateway_runtime,
                        "__call__",
                        Args::new([home.clone()])
                            .with("timeout", timeout.clone())
                            .with("idle_exit", Val::Bool(true)),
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
        if !(world
            .is_true(
                &world
                    .call(&attachable, "__call__", Args::new([receipt.clone()]))
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime_attach:GatewayAttach",
                Args::new([receipt.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.gateway_runtime_attach:GatewayAttach",
            Args::new([
                receipt.clone(),
                call(
                    world,
                    "hermes_cli.gateway_runtime_attach:mint_ticket",
                    Args::new([home.clone(), world.get(&receipt, "endpoint").await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_attach:mint_ticket`
fn mint_ticket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let endpoint = locals.take("endpoint");
        let purpose = locals.take("purpose");
        let scope = locals.take("scope");
        let session_ticket = world
            .look_up("hermes_cli.gateway_client:_session_ticket")
            .await?;
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &session_ticket,
                        "__call__",
                        Args::new([
                            call(
                                world,
                                "hermes_cli.gateway_runtime_attach:Path",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            endpoint.clone(),
                        ])
                        .all_named(
                            &if equal(world, &purpose, &text("interactive")).await? {
                                NewDict::default().done()
                            } else {
                                {
                                    let new_2 = NewDict::default();
                                    new_2.put(text("purpose"), purpose.clone());
                                    new_2.done()
                                }
                            },
                            world,
                        )
                        .await?
                        .all_named(
                            &if world.is_true(&scope).await? {
                                {
                                    let new_3 = NewDict::default();
                                    new_3.put(text("scope"), scope.clone());
                                    new_3.done()
                                }
                            } else {
                                NewDict::default().done()
                            },
                            world,
                        )
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &discoveryerror).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_attach:TicketUnavailable",
                            Args::new([
                                world.get(&exc, "reason").await?,
                                world
                                    .call(&exc, "bounded_detail", Args::new([Val::Int(500)]))
                                    .await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_attach:TicketUnavailable",
                            Args::new([world
                                .get(
                                    &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                                    "__name__",
                                )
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
        "hermes_cli.gateway_runtime_attach:windows_service_session",
        windows_service_session
    ),
    code!(
        "hermes_cli.gateway_runtime_attach:scrub_client_launch_env",
        scrub_client_launch_env
    ),
    code!(
        "hermes_cli.gateway_runtime_attach:TicketUnavailable.__init__",
        ticket_unavailable_init
    ),
    code!(
        "hermes_cli.gateway_runtime_attach:failure_message",
        failure_message
    ),
    code!(
        "hermes_cli.gateway_runtime_attach:attach_gateway",
        attach_gateway
    ),
    code!("hermes_cli.gateway_runtime_attach:mint_ticket", mint_ticket),
];
