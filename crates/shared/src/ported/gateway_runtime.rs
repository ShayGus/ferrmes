//! `hermes_cli.gateway_runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime:endpoint_payload`
fn endpoint_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let payload = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime:asdict",
                        Args::new([endpoint.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_1.put(
                text("capabilities"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world.get(&endpoint, "capabilities").await?]),
                )
                .await?,
            );
            new_1.done()
        };
        if !(world
            .is_true(&world.get(&endpoint, "sessions_only").await?)
            .await?)
        {
            remove_item(world, &payload, &text("sessions_only")).await?;
        }
        Ok(payload.clone())
    })
}

/// `hermes_cli.gateway_runtime:attachable`
fn attachable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        if world.get(&result, "endpoint").await?.is_none() {
            return Ok(Val::Bool(false));
        }
        let restart_wait_reason = world
            .look_up("gateway.drain_control:RESTART_WAIT_REASON")
            .await?;
        Ok({
            let first_1 =
                Val::Bool(equal(world, &world.get(&result, "state").await?, &text("ready")).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (equal(
                        world,
                        &world.get(&result, "state").await?,
                        &text("draining"),
                    )
                    .await?)
                        && (equal(
                            world,
                            &world.get(&result, "reason_code").await?,
                            &restart_wait_reason,
                        )
                        .await?),
                )
            }
        })
    })
}

/// `hermes_cli.gateway_runtime:_canonical_home`
fn canonical_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway_runtime:Path",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:gateway_profile_home`
fn gateway_profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let scope_1 = call(
            world,
            "hermes_cli.gateway_runtime:lock_decision",
            Args::new([home.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let repair = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_runtime:_overlay_owner_home",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway_runtime:Path",
                                        Args::new([home.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?])
                    .with("repair", repair.clone()),
                )
                .await?,
            ));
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

/// `hermes_cli.gateway_runtime:_overlay_owner_home`
fn overlay_owner_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut repair = locals.take("repair");
        let within = locals.take("within");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(home.clone());
        }
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let private_node = world
            .look_up("hermes_cli.gateway_runtime_discovery:_private_node")
            .await?;
        repair = call(
            world,
            "hermes_cli.gateway_runtime:decided",
            Args::new([home.clone(), repair.clone()]),
        )
        .await?;
        let lock = op(world, Op::Div, &home, &text("gateway.lock")).await?;
        let mut target = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &private_node,
                    "__call__",
                    Args::new([home.clone()])
                        .with("kind", text("directory"))
                        .with("home", Val::Bool(true)),
                )
                .await?;
            target = world
                .call(
                    &lock,
                    "resolve",
                    Args::default().with("strict", Val::Bool(true)),
                )
                .await?;
            if !(world
                .is_true(&world.call(&lock, "is_symlink", Args::default()).await?)
                .await?)
                || (!equal(
                    world,
                    &world.get(&target, "name").await?,
                    &text("gateway.lock"),
                )
                .await?)
            {
                return Ok(Flow::Return(home.clone()));
            }
            if !within.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &within,
                                "__call__",
                                Args::new([world.get(&target, "parent").await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime:OverlayOutsideScope",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&target, "parent").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &private_node,
                    "__call__",
                    Args::new([world.get(&target, "parent").await?])
                        .with("kind", text("directory"))
                        .with("home", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "hermes_cli.gateway_runtime:_checked_lock",
                Args::new([target.clone(), repair.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:OSError")?,
                    discoveryerror.clone(),
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(home.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.get(&target, "parent").await
    })
}

/// `hermes_cli.gateway_runtime:_checked_lock`
fn checked_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let repair = locals.take("repair");
        let private_lock = world
            .look_up("hermes_cli.gateway_runtime_discovery:_private_lock")
            .await?;
        let private_node = world
            .look_up("hermes_cli.gateway_runtime_discovery:_private_node")
            .await?;
        if !world.is_true(&repair).await? {
            world
                .call(
                    &private_node,
                    "__call__",
                    Args::new([lock.clone()]).with("kind", text("file")),
                )
                .await?;
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "hermes_cli.gateway_runtime:holding",
            Args::new([Val::Bool(true)]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&private_lock, "__call__", Args::new([lock.clone()]))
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

/// `hermes_cli.gateway_runtime:_owner_state`
fn owner_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let repair = locals.take("repair");
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let private_node = world
            .look_up("hermes_cli.gateway_runtime_discovery:_private_node")
            .await?;
        let missing_owner_state = world
            .look_up("hermes_cli.gateway_runtime_discovery:missing_owner_state")
            .await?;
        if !world.is_true(&repair).await?
            && (!equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
        {
            let mut done_1 = block(async {
                world
                    .call(
                        &private_node,
                        "__call__",
                        Args::new([op(world, Op::Div, &home, &text("gateway.lock")).await?])
                            .with("kind", text("file")),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(text("absent")));
                    })
                    .await;
                } else if takes(
                    world,
                    &error_2,
                    &Val::tuple([world.name("builtins:OSError")?, discoveryerror.clone()]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(text("inaccessible")));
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
        let scope_3 = call(
            world,
            "hermes_cli.gateway_runtime:holding",
            Args::new([repair.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&missing_owner_state, "__call__", Args::new([home.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime:_endpoint`
fn endpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let home = locals.take("home");
        let control_home = locals.take("control_home");
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world
                    .call(&payload, "get", Args::new([text("runtime_protocol")]))
                    .await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || (!equal(
            world,
            &item(world, &payload, &text("runtime_protocol")).await?,
            &Val::Int(1),
        )
        .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("incompatible")]).with("reason_code", text("runtime_protocol")),
            )
            .await;
        }
        let profiles = world
            .call(&payload, "get", Args::new([text("served_profiles")]))
            .await?;
        if !(world
            .is_instance(&profiles, &world.name("builtins:list")?)
            .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")]).with("reason_code", text("profile_mismatch")),
            )
            .await;
        }
        let wanted = call(
            world,
            "hermes_cli.gateway_runtime:_canonical_home",
            Args::new([home.clone()]),
        )
        .await?;
        let matches = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &profiles).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_instance(&p, &world.name("builtins:dict")?).await?
                    && world
                        .is_instance(
                            &world.call(&p, "get", Args::new([text("home")])).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                    && (equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime:_canonical_home",
                            Args::new([item(world, &p, &text("home")).await?]),
                        )
                        .await?,
                        &wanted,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([matches.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            || !(world
                .is_instance(
                    &world
                        .call(
                            &item(world, &matches, &Val::Int(0)).await?,
                            "get",
                            Args::new([text("profile_id")]),
                        )
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(
                    &item(
                        world,
                        &item(world, &matches, &Val::Int(0)).await?,
                        &text("profile_id"),
                    )
                    .await?,
                )
                .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")]).with("reason_code", text("profile_mismatch")),
            )
            .await;
        }
        let state = world
            .call(&payload, "get", Args::new([text("state")]))
            .await?;
        let restart_wait_reason = world
            .look_up("gateway.drain_control:RESTART_WAIT_REASON")
            .await?;
        let restart_wait = Val::Bool(
            (equal(world, &state, &text("draining")).await?)
                && (equal(
                    world,
                    &world
                        .call(&payload, "get", Args::new([text("drain_reason")]))
                        .await?,
                    &restart_wait_reason,
                )
                .await?),
        );
        if (contains(
            world,
            &set(
                world,
                vec![text("starting"), text("draining"), text("conflict")],
            )
            .await?,
            &state,
        )
        .await?)
            && !world.is_true(&restart_wait).await?
        {
            let idle = Val::Bool(
                (equal(world, &state, &text("draining")).await?)
                    && (equal(
                        world,
                        &world
                            .call(&payload, "get", Args::new([text("drain_reason")]))
                            .await?,
                        &text("idle_exit"),
                    )
                    .await?),
            );
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([state.clone()]).with(
                    "reason_code",
                    if world.is_true(&idle).await? {
                        text("idle_exit")
                    } else {
                        Val::None
                    },
                ),
            )
            .await;
        }
        if (!equal(world, &state, &text("ready")).await?) && !world.is_true(&restart_wait).await? {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")])
                    .with("reason_code", text("invalid_runtime_state")),
            )
            .await;
        }
        let capabilities = world
            .call(&payload, "get", Args::new([text("capabilities")]))
            .await?;
        if !(world
            .is_instance(&capabilities, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_4 = true;
                let mut each_6 = Each::of(world, &capabilities).await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let c = thing_7;
                    if !(world.is_instance(&c, &world.name("builtins:str")?).await?) {
                        found_4 = false;
                        break 'search_5;
                    }
                }
                found_4
            })
            || (!contains(world, &capabilities, &text("session-authority-v1")).await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("incompatible")])
                    .with("reason_code", text("session_authority_unavailable")),
            )
            .await;
        }
        let [part_8, part_9] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&payload, "get", Args::new([text("authority_epoch")]))
                    .await?,
                world
                    .call(&payload, "get", Args::new([text("instance_id")]))
                    .await?,
            ]),
        )
        .await?;
        let epoch = part_8;
        let instance = part_9;
        if (!is_same(
            &call(world, "builtins:type", Args::new([epoch.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &epoch, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || !(world
                .is_instance(&instance, &world.name("builtins:str")?)
                .await?)
            || !world.is_true(&instance).await?
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")])
                    .with("reason_code", text("invalid_runtime_identity")),
            )
            .await;
        }
        let origin = world
            .call(&payload, "get", Args::new([text("api_origin")]))
            .await?;
        if !(world
            .is_instance(&origin, &world.name("builtins:str")?)
            .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")]).with("reason_code", text("invalid_api_origin")),
            )
            .await;
        }
        let mut done_10 = block(async {
            let parsed = call(
                world,
                "hermes_cli.gateway_runtime:urlsplit",
                Args::new([origin.clone()]),
            )
            .await?;
            if (!contains(
                world,
                &set(world, vec![text("http"), text("https")]).await?,
                &world.get(&parsed, "scheme").await?,
            )
            .await?)
                || !(world
                    .is_true(&world.get(&parsed, "hostname").await?)
                    .await?)
                || (!world.get(&parsed, "username").await?.is_none())
                || (!world.get(&parsed, "password").await?.is_none())
                || world.is_true(&world.get(&parsed, "path").await?).await?
                || world.is_true(&world.get(&parsed, "query").await?).await?
                || world
                    .is_true(&world.get(&parsed, "fragment").await?)
                    .await?
                || !(world.is_true(&world.get(&parsed, "port").await?).await?)
                || !(world
                    .is_true(
                        &world
                            .get(
                                &call(
                                    world,
                                    "ipaddress:ip_address",
                                    Args::new([world.get(&parsed, "hostname").await?]),
                                )
                                .await?,
                                "is_loopback",
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.gateway_runtime:GatewayDiscovery",
                        Args::new([text("inaccessible")])
                            .with("reason_code", text("invalid_api_origin")),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:ValueError")?).await? {
                done_10 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("invalid_api_origin")),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let supervisor = world
            .call(&payload, "get", Args::new([text("supervisor")]))
            .await?;
        if !contains(
            world,
            &set(
                world,
                vec![
                    text("none"),
                    text("systemd"),
                    text("launchd"),
                    text("windows"),
                    text("external"),
                ],
            )
            .await?,
            &supervisor,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")]).with("reason_code", text("invalid_supervisor")),
            )
            .await;
        }
        let mut code_sha = Val::None;
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([
                if world.is_true(&restart_wait).await? {
                    text("draining")
                } else {
                    text("ready")
                },
                call(
                    world,
                    "hermes_cli.gateway_runtime:GatewayEndpoint",
                    Args::default()
                        .with(
                            "profile_id",
                            item(
                                world,
                                &item(world, &matches, &Val::Int(0)).await?,
                                &text("profile_id"),
                            )
                            .await?,
                        )
                        .with("instance_id", instance.clone())
                        .with("authority_epoch", epoch.clone())
                        .with("runtime_protocol", Val::Int(1))
                        .with("api_origin", origin.clone())
                        .with("supervisor", supervisor.clone())
                        .with(
                            "capabilities",
                            call(
                                world,
                                "builtins:frozenset",
                                Args::new([capabilities.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "control_home",
                            if !control_home.is_none() {
                                call(world, "builtins:str", Args::new([control_home.clone()]))
                                    .await?
                            } else {
                                Val::None
                            },
                        )
                        .with(
                            "code_sha",
                            if world
                                .is_instance(
                                    &{
                                        code_sha = world
                                            .call(&payload, "get", Args::new([text("code_sha")]))
                                            .await?;
                                        code_sha.clone()
                                    },
                                    &world.name("builtins:str")?,
                                )
                                .await?
                                && world.is_true(&code_sha).await?
                            {
                                code_sha.clone()
                            } else {
                                Val::None
                            },
                        )
                        .with(
                            "sessions_only",
                            Val::Bool(matches!(
                                world
                                    .call(&payload, "get", Args::new([text("sessions_only")]))
                                    .await?,
                                Val::Bool(true)
                            )),
                        ),
                )
                .await?,
            ])
            .with(
                "reason_code",
                if world.is_true(&restart_wait).await? {
                    restart_wait_reason.clone()
                } else {
                    Val::None
                },
            ),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:control_home_for`
fn control_home_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let endpoint = locals.take("endpoint");
        if !endpoint.is_none()
            && world
                .is_true(&world.get(&endpoint, "control_home").await?)
                .await?
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:Path",
                Args::new([world.get(&endpoint, "control_home").await?]),
            )
            .await;
        }
        Ok(home.clone())
    })
}

/// `hermes_cli.gateway_runtime:_starting_multiplexer_root`
fn starting_multiplexer_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut repair = locals.take("repair");
        let implied_host_root = world
            .look_up("hermes_cli.gateway_runtime_multiplex:implied_host_root")
            .await?;
        repair = call(
            world,
            "hermes_cli.gateway_runtime:decided",
            Args::new([home.clone(), repair.clone()]),
        )
        .await?;
        let root = world
            .call(&implied_host_root, "__call__", Args::new([home.clone()]))
            .await?;
        Ok(
            if !root.is_none()
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime:_owner_state",
                        Args::new([root.clone(), repair.clone()]),
                    )
                    .await?,
                    &text("starting"),
                )
                .await?)
            {
                root.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_runtime:_standalone_multiplexer_reason`
fn standalone_multiplexer_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let recorded_standalone_reason = world
            .look_up("hermes_cli.gateway_multiplex_mode:recorded_standalone_reason")
            .await?;
        let reason = world
            .call(
                &recorded_standalone_reason,
                "__call__",
                Args::new([op(world, Op::Div, &root, &text("gateway_state.json")).await?]),
            )
            .await?;
        Ok(if world.is_true(&reason).await? {
            item(
                world,
                &reason,
                &slice(world, Val::None, Val::Int(500), Val::None).await?,
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_runtime:_awaited_root_refusal`
fn awaited_root_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let reserved = locals.take("reserved");
        let waiting = locals.take("waiting");
        let roots = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_4 = Vec::new();
                            all_4.push(reserved.clone());
                            all_4.extend(world.items(&waiting).await?);
                            all_4
                        }),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let root = thing_3;
                        if !(!root.is_none() && (!equal(world, &root, &home).await?)) {
                            continue;
                        }
                        all_1.push(root.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "builtins:filter",
                    Args::new([
                        Val::None,
                        call(
                            world,
                            "builtins:map",
                            Args::new([
                                world
                                    .look_up(
                                        "hermes_cli.gateway_runtime:_standalone_multiplexer_reason",
                                    )
                                    .await?,
                                roots.clone(),
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                Val::None,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_parked_by_multiplexer`
fn parked_by_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let home = locals.take("home");
        let parked = world
            .call(&payload, "get", Args::new([text("parked_profiles")]))
            .await?;
        if !(world
            .is_instance(&parked, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let name = world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([world.get(&home, "name").await?]),
            )
            .await?;
        let reason = {
            let mut found_1 = None;
            let mut each_3 =
                Each::of(world, &world.call(&parked, "items", Args::default()).await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let n = part_5;
                let r = part_6;
                if !(equal(
                    world,
                    &world
                        .call(
                            &normalize_profile_name,
                            "__call__",
                            Args::new([call(world, "builtins:str", Args::new([n.clone()])).await?]),
                        )
                        .await?,
                    &name,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(r.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if reason.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("inaccessible")])
                .with("reason_code", text("profile_parked"))
                .with("detail", {
                    let first_7 = item(
                        world,
                        &call(world, "builtins:str", Args::new([reason.clone()])).await?,
                        &slice(world, Val::None, Val::Int(500), Val::None).await?,
                    )
                    .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::None
                    }
                }),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_refused_owner_verdict`
fn refused_owner_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let refusedowner = world
            .look_up("gateway.runtime_bootstrap_windows:RefusedOwner")
            .await?;
        if world.is_instance(&exc, &refusedowner).await? {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("inaccessible")])
                    .with("reason_code", world.get(&exc, "reason_code").await?)
                    .with(
                        "detail",
                        call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    ),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime:_served_by_multiplexer`
fn served_by_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let query_identify = world
            .look_up("hermes_cli.gateway_runtime_discovery:query_identify")
            .await?;
        let multiplexer_root_for = world
            .look_up("hermes_cli.gateway_runtime_multiplex:multiplexer_root_for")
            .await?;
        let root = world
            .call(&multiplexer_root_for, "__call__", Args::new([home.clone()]))
            .await?;
        if root.is_none() {
            return Ok(Val::None);
        }
        let mut payload = Val::None;
        let mut done_1 = block(async {
            payload = world
                .call(
                    &query_identify,
                    "__call__",
                    Args::new([root.clone()]).with("timeout", timeout.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let named = call(
                        world,
                        "hermes_cli.gateway_runtime:_refused_owner_verdict",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    if named.is_none() {
                        return Ok(Flow::Return(Val::None));
                    }
                    let host_serves_named_profile = world
                        .look_up("hermes_cli.gateway_multiplex_mode:host_serves_named_profile")
                        .await?;
                    if matches!(
                        world
                            .call(
                                &host_serves_named_profile,
                                "__call__",
                                Args::new([root.clone(), home.clone()])
                            )
                            .await?,
                        Val::Bool(false)
                    ) {
                        return Ok(Flow::Return(Val::None));
                    }
                    return Ok(Flow::Return(named.clone()));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:ConnectionRefusedError")?,
                    world.name("builtins:TimeoutError")?,
                    discoveryerror.clone(),
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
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
        let result = call(
            world,
            "hermes_cli.gateway_runtime:_endpoint",
            Args::new([payload.clone(), home.clone()]).with("control_home", root.clone()),
        )
        .await?;
        if (equal(
            world,
            &world.get(&result, "state").await?,
            &text("inaccessible"),
        )
        .await?)
            && (equal(
                world,
                &world.get(&result, "reason_code").await?,
                &text("profile_mismatch"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.gateway_runtime:_parked_by_multiplexer",
                Args::new([payload.clone(), home.clone()]),
            )
            .await;
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.gateway_runtime:_owner_pid`
fn owner_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_process_start_time = world
            .look_up("gateway.status:_get_process_start_time")
            .await?;
        let live_pid_from_record = world
            .look_up("gateway.status:_live_pid_from_record")
            .await?;
        let read_json_file = world.look_up("gateway.status:_read_json_file").await?;
        let record_matches_live_gateway_pid = world
            .look_up("gateway.status:_record_matches_live_gateway_pid")
            .await?;
        let recorded_gateway_home_conflicts = world
            .look_up("gateway.status:recorded_gateway_home_conflicts")
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("gateway.pid"), text("gateway.lock")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let record = world
                .call(
                    &read_json_file,
                    "__call__",
                    Args::new([op(world, Op::Div, &home, &name).await?])
                        .with("bare_pid_ok", Val::Bool(true)),
                )
                .await?;
            let pid = world
                .call(
                    &live_pid_from_record,
                    "__call__",
                    Args::new([record.clone()]),
                )
                .await?;
            if pid.is_none()
                || (equal(
                    world,
                    &pid,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?)
            {
                continue;
            }
            let recorded = world
                .call(&record, "get", Args::new([text("start_time")]))
                .await?;
            if recorded.is_none()
                || (!equal(
                    world,
                    &recorded,
                    &world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &recorded_gateway_home_conflicts,
                            "__call__",
                            Args::new([record.clone()]).with("expected_home", home.clone()),
                        )
                        .await?,
                )
                .await?
            {
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &record_matches_live_gateway_pid,
                            "__call__",
                            Args::new([record.clone(), pid.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            return Ok(pid.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime:_refused`
fn refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let windows = locals.take("windows");
        let mut pid = Val::None;
        if world.is_true(&windows).await?
            && (!{
                pid = call(
                    world,
                    "hermes_cli.gateway_runtime:_owner_pid",
                    Args::new([home.clone()]),
                )
                .await?;
                pid.clone()
            }
            .is_none())
        {
            let probe_refused_owner = world
                .look_up("gateway.runtime_bootstrap_windows:probe_refused_owner")
                .await?;
            let mut named = Val::None;
            let mut done_1 = block(async {
                named = world
                    .call(&probe_refused_owner, "__call__", Args::new([pid.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        named = Val::None;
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
            if !named.is_none() {
                return call(
                    world,
                    "hermes_cli.gateway_runtime:GatewayDiscovery",
                    Args::new([text("inaccessible")])
                        .with("reason_code", item(world, &named, &Val::Int(0)).await?)
                        .with("detail", item(world, &named, &Val::Int(1)).await?),
                )
                .await;
            }
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("inaccessible")]).with("reason_code", text("authorization")),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_missing_owner_verdict`
fn missing_owner_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let repair = locals.take("repair");
        let state = call(
            world,
            "hermes_cli.gateway_runtime:_owner_state",
            Args::new([
                home.clone(),
                call(
                    world,
                    "hermes_cli.gateway_runtime:decided",
                    Args::new([home.clone(), repair.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        if (equal(world, &state, &text("inaccessible")).await?)
            && (!equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
        {
            let unreadable_lock_recovery = world
                .look_up("gateway.runtime_ownership:unreadable_lock_recovery")
                .await?;
            let mut detail = Val::None;
            if world
                .is_true(&{
                    detail = world
                        .call(
                            &unreadable_lock_recovery,
                            "__call__",
                            Args::new([op(world, Op::Div, &home, &text("gateway.lock")).await?]),
                        )
                        .await?;
                    detail.clone()
                })
                .await?
            {
                return call(
                    world,
                    "hermes_cli.gateway_runtime:GatewayDiscovery",
                    Args::new([state.clone()])
                        .with("reason_code", text("foreign_stale_lock"))
                        .with("detail", detail.clone()),
                )
                .await;
            }
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([state.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:discover_gateway_endpoint`
fn discover_gateway_endpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let timeout = locals.take("timeout");
        let scope_1 = call(
            world,
            "hermes_cli.gateway_runtime:lock_decision",
            Args::new([profile_home.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let repair = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_runtime:_discover_gateway_endpoint",
                    Args::new([profile_home.clone()])
                        .with("timeout", timeout.clone())
                        .with("repair", repair.clone()),
                )
                .await?,
            ));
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

/// `hermes_cli.gateway_runtime:_discover_gateway_endpoint`
fn discover_gateway_endpoint_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let timeout = locals.take("timeout");
        let repair = locals.take("repair");
        let discoveryerror = world
            .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
            .await?;
        let query_identify = world
            .look_up("hermes_cli.gateway_runtime_discovery:query_identify")
            .await?;
        if !(world
            .is_true(&call(world, "math:isfinite", Args::new([timeout.clone()])).await?)
            .await?)
            || (ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("timeout must be finite and positive")]),
                )
                .await?,
            )
            .await);
        }
        let home = call(
            world,
            "hermes_cli.gateway_runtime:_overlay_owner_home",
            Args::new([call(
                world,
                "hermes_cli.gateway_runtime:Path",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_runtime:_canonical_home",
                    Args::new([profile_home.clone()]),
                )
                .await?]),
            )
            .await?])
            .with("repair", repair.clone()),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_runtime:_endpoint",
                    Args::new([
                        world
                            .call(
                                &query_identify,
                                "__call__",
                                Args::new([home.clone()]).with("timeout", timeout.clone()),
                            )
                            .await?,
                        home.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:ConnectionRefusedError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    let served = call(
                        world,
                        "hermes_cli.gateway_runtime:_served_by_multiplexer",
                        Args::new([home.clone()]).with("timeout", timeout.clone()),
                    )
                    .await?;
                    if !served.is_none() {
                        return Ok(Flow::Return(served.clone()));
                    }
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:_missing_owner_verdict",
                            Args::new([home.clone()]).with("repair", repair.clone()),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:TimeoutError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("control_timeout")),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_2, &discoveryerror).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", world.get(&exc, "reason").await?)
                                .with(
                                    "detail",
                                    world
                                        .call(&exc, "bounded_detail", Args::new([Val::Int(500)]))
                                        .await?,
                                ),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let named = call(
                        world,
                        "hermes_cli.gateway_runtime:_refused_owner_verdict",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(if !named.is_none() {
                        named.clone()
                    } else {
                        call(
                            world,
                            "hermes_cli.gateway_runtime:_refused",
                            Args::new([home.clone()]),
                        )
                        .await?
                    }));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("invalid_control_peer")),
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

/// `hermes_cli.gateway_runtime:_update_fenced`
fn update_fenced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = locals.take("homes");
        let time = world.look_up("time").await?;
        let update_lock = world.look_up("hermes_cli.update_lock").await?;
        let mut raw = Val::None;
        let mut each_1 = Each::of(world, &homes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let fence_home = thing_2;
            let path = op(
                world,
                Op::Div,
                &fence_home,
                &world.get(&update_lock, "MARKER_NAME").await?,
            )
            .await?;
            let mut done_3 = block(async {
                raw = world.call(&path, "read_bytes", Args::default()).await?;
                if !world.is_true(&raw).await? {
                    if ordered(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &world.call(&time, "time", Args::default()).await?,
                            &world
                                .get(
                                    &world.call(&path, "stat", Args::default()).await?,
                                    "st_mtime",
                                )
                                .await?,
                        )
                        .await?,
                        &world
                            .get(&update_lock, "EMPTY_MARKER_GRACE_SECONDS")
                            .await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if (contains(
                world,
                &set(world, vec![text("live"), text("ours")]).await?,
                &item(
                    world,
                    &world
                        .call(&update_lock, "judge_marker", Args::new([raw.clone()]))
                        .await?,
                    &Val::Int(0),
                )
                .await?,
            )
            .await?)
                || world
                    .is_true(
                        &world
                            .call(&update_lock, "checkout_lock_held", Args::default())
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_runtime:_fenced_verdict`
fn fenced_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let observed = call(
            world,
            "hermes_cli.gateway_runtime:discover_gateway_endpoint",
            Args::new([home.clone()]).with("timeout", timeout.clone()),
        )
        .await?;
        if (equal(
            world,
            &world.get(&observed, "state").await?,
            &text("draining"),
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime:attachable",
                        Args::new([observed.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(observed.clone());
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("draining")]).with("reason_code", text("update_paused")),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:run_elsewhere_verdict`
fn run_elsewhere_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let run_elsewhere_for_home = world
            .look_up("hermes_cli.profiles_run_elsewhere:run_elsewhere_for_home")
            .await?;
        let mut elsewhere = Val::None;
        if {
            elsewhere = world
                .call(
                    &run_elsewhere_for_home,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            elsewhere.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("inaccessible")])
                .with("reason_code", text("profile_runs_elsewhere"))
                .with(
                    "detail",
                    item(
                        world,
                        &world.call(&elsewhere, "message", Args::default()).await?,
                        &slice(world, Val::None, Val::Int(500), Val::None).await?,
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_observe_replacing_stale`
fn observe_replacing_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.take("deadline");
        let replaced = locals.take("replaced");
        let remaining = world
            .look_up("hermes_cli.gateway_runtime_service:remaining")
            .await?;
        let mut refused = Val::None;
        if !{
            refused = call(
                world,
                "hermes_cli.gateway_runtime:run_elsewhere_verdict",
                Args::new([home.clone()]),
            )
            .await?;
            refused.clone()
        }
        .is_none()
        {
            return Ok(refused.clone());
        }
        let observed = call(
            world,
            "hermes_cli.gateway_runtime:discover_gateway_endpoint",
            Args::new([home.clone()]).with(
                "timeout",
                world
                    .call(&remaining, "__call__", Args::new([deadline.clone()]))
                    .await?,
            ),
        )
        .await?;
        if replaced.is_none()
            || (!equal(
                world,
                &world.get(&observed, "state").await?,
                &text("incompatible"),
            )
            .await?)
            || (!equal(
                world,
                &world.get(&observed, "reason_code").await?,
                &text("runtime_protocol"),
            )
            .await?)
        {
            return Ok(observed.clone());
        }
        if contains(world, &replaced, &home).await? {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("incompatible")])
                    .with("reason_code", text("runtime_protocol"))
                    .with(
                        "detail",
                        world
                            .look_up("hermes_cli.gateway_runtime:_REPLACE_FAILED_DETAIL")
                            .await?,
                    ),
            )
            .await;
        }
        let replace = world.look_up("hermes_cli.gateway_runtime_replace").await?;
        world
            .call(&replaced, "add", Args::new([home.clone()]))
            .await?;
        let refusal = world
            .call(
                &replace,
                "replace_incompatible_owner",
                Args::new([home.clone()]).with("deadline", deadline.clone()),
            )
            .await?;
        if !refusal.is_none() {
            return call(
                world,
                "hermes_cli.gateway_runtime:GatewayDiscovery",
                Args::new([text("incompatible")])
                    .with("reason_code", text("runtime_protocol"))
                    .with(
                        "detail",
                        world
                            .call(
                                &world.get(&replace, "REFUSAL_DETAIL").await?,
                                "get",
                                Args::new([
                                    refusal.clone(),
                                    world
                                        .look_up(
                                            "hermes_cli.gateway_runtime:_REPLACE_FAILED_DETAIL",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                    ),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("draining")]).with("reason_code", text("replaced")),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_upgrade_sessions_only`
fn upgrade_sessions_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let observed = locals.take("observed");
        let deadline = locals.take("deadline");
        let replaced = locals.take("replaced");
        let full = locals.take("full");
        let endpoint = world.get(&observed, "endpoint").await?;
        if !world.is_true(&full).await?
            || replaced.is_none()
            || (contains(world, &replaced, &home).await?)
        {
            return Ok(observed.clone());
        }
        if (!equal(world, &world.get(&observed, "state").await?, &text("ready")).await?)
            || endpoint.is_none()
            || !(world
                .is_true(&world.get(&endpoint, "sessions_only").await?)
                .await?)
        {
            return Ok(observed.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_runtime:_owner_has_live_work",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_runtime:control_home_for",
                        Args::new([home.clone(), endpoint.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(observed.clone());
        }
        let replace = world.look_up("hermes_cli.gateway_runtime_replace").await?;
        world
            .call(&replaced, "add", Args::new([home.clone()]))
            .await?;
        if !world
            .call(
                &replace,
                "replace_incompatible_owner",
                Args::new([home.clone()]).with("deadline", deadline.clone()),
            )
            .await?
            .is_none()
        {
            return Ok(observed.clone());
        }
        call(
            world,
            "hermes_cli.gateway_runtime:GatewayDiscovery",
            Args::new([text("draining")]).with("reason_code", text("replaced")),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime:_owner_has_live_work`
fn owner_has_live_work(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let control_home = locals.take("control_home");
        let live_work = world
            .look_up("hermes_cli.gateway_lifecycle_guards:live_work")
            .await?;
        let work = world
            .call(&live_work, "__call__", Args::new([control_home.clone()]))
            .await?;
        Ok({
            let first_2 = Val::Bool(work.is_none());
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = world
                            .call(&work, "get", Args::new([text("active_agents")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(&work, "get", Args::new([text("active_work")]))
                                .await?
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_runtime:_spawn_mode`
fn spawn_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions_only = locals.take("sessions_only");
        Ok(if world.is_true(&sessions_only).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("sessions_only"), Val::Bool(true));
                new_1.done()
            }
        } else {
            NewDict::default().done()
        })
    })
}

/// `hermes_cli.gateway_runtime:ensure_gateway_runtime`
fn ensure_gateway_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let timeout = locals.take("timeout");
        let idle_exit = locals.take("idle_exit");
        let sessions_only = locals.take("sessions_only");
        let replace_existing = locals.take("replace_existing");
        let scope_1 = call(
            world,
            "hermes_cli.gateway_runtime:lock_decision",
            Args::new([profile_home.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let repair = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_runtime:_ensure_gateway_runtime",
                    Args::new([profile_home.clone()])
                        .with("timeout", timeout.clone())
                        .with("idle_exit", idle_exit.clone())
                        .with("sessions_only", sessions_only.clone())
                        .with("repair", repair.clone())
                        .with("replace_existing", replace_existing.clone()),
                )
                .await?,
            ));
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

/// `hermes_cli.gateway_runtime:_ensure_gateway_runtime`
fn ensure_gateway_runtime_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let timeout = locals.take("timeout");
        let idle_exit = locals.take("idle_exit");
        let sessions_only = locals.take("sessions_only");
        let repair = locals.take("repair");
        let replace_existing = locals.take("replace_existing");
        let time = world.look_up("time").await?;
        let runtimestarterror = world
            .look_up("hermes_cli.gateway_runtime_service:RuntimeStartError")
            .await?;
        let discover_existing_gateway_service = world
            .look_up("hermes_cli.gateway_runtime_service:discover_existing_gateway_service")
            .await?;
        let remaining = world
            .look_up("hermes_cli.gateway_runtime_service:remaining")
            .await?;
        let start_existing_gateway_service = world
            .look_up("hermes_cli.gateway_runtime_service:start_existing_gateway_service")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        let gatewayjob = world
            .look_up("hermes_cli.gateway_launchd_runtime:GatewayJob")
            .await?;
        let startrunway = world
            .look_up("hermes_cli.gateway_runtime_progress:StartRunway")
            .await?;
        let runway = world
            .call(
                &startrunway,
                "__call__",
                Args::new([
                    timeout.clone(),
                    world
                        .look_up("hermes_cli.gateway_runtime:DEFAULT_ENSURE_TIMEOUT")
                        .await?,
                ]),
            )
            .await?;
        let mut deadline = world.get(&runway, "deadline").await?;
        let home = call(
            world,
            "hermes_cli.gateway_runtime:_overlay_owner_home",
            Args::new([call(
                world,
                "hermes_cli.gateway_runtime:Path",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_runtime:_canonical_home",
                    Args::new([profile_home.clone()]),
                )
                .await?]),
            )
            .await?])
            .with("repair", repair.clone()),
        )
        .await?;
        let mut requested = Val::Bool(false);
        let mut child = Val::None;
        let [part_1, part_2] = unpack(world, &Val::tuple([home.clone(), Val::Int(0)])).await?;
        let mut child_home = part_1;
        let mut child_offset = part_2;
        let waiting = NewDict::default().done();
        let mut retiring = Val::Bool(false);
        let replaced = if world.is_true(&replace_existing).await? {
            call(world, "builtins:set", Args::default()).await?
        } else {
            Val::None
        };
        let mut delay = Val::Float(0.025);
        let mut done_3 = block(async {
            let mut refresh_ready_owner_launcher = Val::None;
            let mut startup_failure_report = Val::None;
            let mut reason = Val::None;
            let mut implied_host_root = Val::None;
            let mut multiplexer_serves_home = Val::None;
            let mut target = Val::None;
            let mut service = Val::None;
            let mut host = Val::None;
            let mut spawn_unmanaged_gateway = Val::None;
            let mut stdio_log_size = Val::None;
            loop {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_runtime:_update_fenced",
                            Args::new([set(
                                world,
                                vec![
                                    home.clone(),
                                    world
                                        .call(&get_process_hermes_home, "__call__", Args::default())
                                        .await?,
                                    world
                                        .call(&get_default_hermes_root, "__call__", Args::default())
                                        .await?,
                                ],
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:_fenced_verdict",
                            Args::new([
                                home.clone(),
                                world
                                    .call(&remaining, "__call__", Args::new([deadline.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    ));
                }
                deadline = world
                    .call(
                        &runway,
                        "extend",
                        Args::new([
                            call(world, "builtins:tuple", Args::new([waiting.clone()])).await?,
                            child.clone(),
                        ]),
                    )
                    .await?;
                if world.is_instance(&child, &gatewayjob).await? {
                    world
                        .call(&child, "extend_deadline", Args::new([deadline.clone()]))
                        .await?;
                }
                let status = if !child.is_none() {
                    world.call(&child, "poll", Args::default()).await?
                } else {
                    Val::None
                };
                let mut observed = {
                    let first_4 = call(
                        world,
                        "hermes_cli.gateway_runtime:run_elsewhere_verdict",
                        Args::new([profile_home.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        call(
                            world,
                            "hermes_cli.gateway_runtime:_observe_replacing_stale",
                            Args::new([home.clone(), deadline.clone(), replaced.clone()]),
                        )
                        .await?
                    }
                };
                observed = call(
                    world,
                    "hermes_cli.gateway_runtime:_upgrade_sessions_only",
                    Args::new([
                        home.clone(),
                        observed.clone(),
                        deadline.clone(),
                        replaced.clone(),
                    ])
                    .with(
                        "full",
                        Val::Bool(
                            !(world.is_true(&idle_exit).await?
                                || world.is_true(&sessions_only).await?),
                        ),
                    ),
                )
                .await?;
                if equal(
                    world,
                    &world.get(&observed, "reason_code").await?,
                    &text("control_timeout"),
                )
                .await?
                {
                    continue;
                }
                if (equal(
                    world,
                    &world.get(&observed, "state").await?,
                    &text("draining"),
                )
                .await?)
                    && (contains(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_runtime:_RETIRING")
                            .await?,
                        &world.get(&observed, "reason_code").await?,
                    )
                    .await?)
                {
                    let [part_5, part_6, part_7] = unpack(
                        world,
                        &Val::tuple([Val::Bool(true), Val::Bool(false), Val::None]),
                    )
                    .await?;
                    retiring = part_5;
                    requested = part_6;
                    child = part_7;
                    world.call(&waiting, "clear", Args::default()).await?;
                    world
                        .call(
                            &time,
                            "sleep",
                            Args::new([call(
                                world,
                                "builtins:min",
                                Args::new([
                                    Val::Float(0.1),
                                    world
                                        .call(&remaining, "__call__", Args::new([deadline.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    continue;
                }
                if !contains(
                    world,
                    &set(world, vec![text("absent"), text("starting")]).await?,
                    &world.get(&observed, "state").await?,
                )
                .await?
                {
                    refresh_ready_owner_launcher = world
                        .look_up("hermes_cli.gateway_runtime_service:refresh_ready_owner_launcher")
                        .await?;
                    world
                        .call(
                            &refresh_ready_owner_launcher,
                            "__call__",
                            Args::new([home.clone(), observed.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(observed.clone()));
                }
                if !status.is_none()
                    && (equal(
                        world,
                        &world.get(&observed, "state").await?,
                        &text("absent"),
                    )
                    .await?)
                {
                    startup_failure_report = world
                        .look_up("hermes_cli.gateway_runtime_start:startup_failure_report")
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("runtime_exited"))
                                .with(
                                    "detail",
                                    world
                                        .call(
                                            &startup_failure_report,
                                            "__call__",
                                            Args::new([
                                                child_home.clone(),
                                                child_offset.clone(),
                                                status.clone(),
                                                world.get(&child, "pid").await?,
                                            ]),
                                        )
                                        .await?,
                                ),
                        )
                        .await?,
                    ));
                }
                if (equal(
                    world,
                    &world.get(&observed, "state").await?,
                    &text("starting"),
                )
                .await?)
                    && !world.is_true(&retiring).await?
                {
                    requested = Val::Bool(true);
                    put_item(world, &waiting, &home, Val::None).await?;
                }
                if equal(
                    world,
                    &world.get(&observed, "state").await?,
                    &text("absent"),
                )
                .await?
                {
                    retiring = Val::Bool(false);
                }
                let reserved = if (equal(
                    world,
                    &world.get(&observed, "state").await?,
                    &text("absent"),
                )
                .await?)
                    && !world.is_true(&requested).await?
                {
                    call(
                        world,
                        "hermes_cli.gateway_runtime:_starting_multiplexer_root",
                        Args::new([home.clone()]).with("repair", repair.clone()),
                    )
                    .await?
                } else {
                    Val::None
                };
                if world
                    .is_true(&{
                        reason = call(
                            world,
                            "hermes_cli.gateway_runtime:_awaited_root_refusal",
                            Args::new([home.clone(), reserved.clone(), waiting.clone()]),
                        )
                        .await?;
                        reason.clone()
                    })
                    .await?
                {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("profile_parked"))
                                .with("detail", reason.clone()),
                        )
                        .await?,
                    ));
                }
                if !reserved.is_none() {
                    requested = Val::Bool(true);
                    put_item(world, &waiting, &reserved, Val::None).await?;
                }
                if (equal(
                    world,
                    &world.get(&observed, "state").await?,
                    &text("absent"),
                )
                .await?)
                    && !world.is_true(&requested).await?
                {
                    implied_host_root = world
                        .look_up("hermes_cli.gateway_runtime_multiplex:implied_host_root")
                        .await?;
                    multiplexer_serves_home = world
                        .look_up("hermes_cli.gateway_runtime_multiplex:multiplexer_serves_home")
                        .await?;
                    target = {
                        let first_8 = world
                            .call(
                                &multiplexer_serves_home,
                                "__call__",
                                Args::new([home.clone()]),
                            )
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            home.clone()
                        }
                    };
                    service = world
                        .call(
                            &discover_existing_gateway_service,
                            "__call__",
                            Args::new([target.clone()]).with("deadline", deadline.clone()),
                        )
                        .await?;
                    if service.is_none()
                        && (equal(world, &target, &home).await?)
                        && (!{
                            host = world
                                .call(&implied_host_root, "__call__", Args::new([home.clone()]))
                                .await?;
                            host.clone()
                        }
                        .is_none())
                    {
                        target = host.clone();
                        service = world
                            .call(
                                &discover_existing_gateway_service,
                                "__call__",
                                Args::new([target.clone()]).with("deadline", deadline.clone()),
                            )
                            .await?;
                    }
                    observed = call(
                        world,
                        "hermes_cli.gateway_runtime:discover_gateway_endpoint",
                        Args::new([home.clone()]).with(
                            "timeout",
                            world
                                .call(&remaining, "__call__", Args::new([deadline.clone()]))
                                .await?,
                        ),
                    )
                    .await?;
                    if !equal(
                        world,
                        &world.get(&observed, "state").await?,
                        &text("absent"),
                    )
                    .await?
                    {
                        world
                            .call(
                                &waiting,
                                "update",
                                Args::new([world
                                    .call(
                                        &world.name("builtins:dict")?,
                                        "fromkeys",
                                        Args::new([
                                            if equal(
                                                world,
                                                &world.get(&observed, "state").await?,
                                                &text("starting"),
                                            )
                                            .await?
                                            {
                                                list(vec![home.clone()])
                                            } else {
                                                list(vec![])
                                            },
                                        ]),
                                    )
                                    .await?]),
                            )
                            .await?;
                        continue;
                    }
                    if !service.is_none() {
                        world
                            .call(
                                &start_existing_gateway_service,
                                "__call__",
                                Args::new([service.clone()]).with("deadline", deadline.clone()),
                            )
                            .await?;
                    } else {
                        spawn_unmanaged_gateway = world
                            .look_up("hermes_cli.gateway_runtime_start:spawn_unmanaged_gateway")
                            .await?;
                        stdio_log_size = world
                            .look_up("hermes_cli.gateway_runtime_start:stdio_log_size")
                            .await?;
                        let [part_9, part_10] = unpack(
                            world,
                            &Val::tuple([
                                target.clone(),
                                world
                                    .call(&stdio_log_size, "__call__", Args::new([target.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?;
                        child_home = part_9;
                        child_offset = part_10;
                        child = world
                            .call(
                                &spawn_unmanaged_gateway,
                                "__call__",
                                Args::new([target.clone()])
                                    .with("deadline", deadline.clone())
                                    .with("idle_exit", idle_exit.clone())
                                    .all_named(
                                        &call(
                                            world,
                                            "hermes_cli.gateway_runtime:_spawn_mode",
                                            Args::new([sessions_only.clone()]),
                                        )
                                        .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?;
                    }
                    requested = Val::Bool(true);
                    put_item(world, &waiting, &target, Val::None).await?;
                }
                world
                    .call(
                        &time,
                        "sleep",
                        Args::new([call(
                            world,
                            "builtins:min",
                            Args::new([
                                delay.clone(),
                                call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        Val::Float(0.0),
                                        op(
                                            world,
                                            Op::Sub,
                                            &deadline,
                                            &world
                                                .call(&time, "monotonic", Args::default())
                                                .await?,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                delay = call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(world, Op::Mul, &delay, &Val::Float(1.5)).await?,
                        Val::Float(0.05),
                    ]),
                )
                .await?;
            }
        })
        .await;
        if let Err(error_11) = &done_3 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:TimeoutError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("starting")]).with("reason_code", text("deadline")),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_11, &runtimestarterror).await? {
                let exc = Val::from(error_11.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([world.get(&exc, "state").await?])
                                .with("reason_code", world.get(&exc, "reason").await?)
                                .with("detail", world.get(&exc, "detail").await?),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_11, &world.name("builtins:PermissionError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:_refused",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway_runtime:GatewayDiscovery",
                            Args::new([text("inaccessible")])
                                .with("reason_code", text("runtime_start_failed")),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime:endpoint_payload",
        endpoint_payload
    ),
    code!("hermes_cli.gateway_runtime:attachable", attachable),
    code!("hermes_cli.gateway_runtime:_canonical_home", canonical_home),
    code!(
        "hermes_cli.gateway_runtime:gateway_profile_home",
        gateway_profile_home
    ),
    code!(
        "hermes_cli.gateway_runtime:_overlay_owner_home",
        overlay_owner_home
    ),
    code!("hermes_cli.gateway_runtime:_checked_lock", checked_lock),
    code!("hermes_cli.gateway_runtime:_owner_state", owner_state),
    code!("hermes_cli.gateway_runtime:_endpoint", endpoint),
    code!(
        "hermes_cli.gateway_runtime:control_home_for",
        control_home_for
    ),
    code!(
        "hermes_cli.gateway_runtime:_starting_multiplexer_root",
        starting_multiplexer_root
    ),
    code!(
        "hermes_cli.gateway_runtime:_standalone_multiplexer_reason",
        standalone_multiplexer_reason
    ),
    code!(
        "hermes_cli.gateway_runtime:_awaited_root_refusal",
        awaited_root_refusal
    ),
    code!(
        "hermes_cli.gateway_runtime:_parked_by_multiplexer",
        parked_by_multiplexer
    ),
    code!(
        "hermes_cli.gateway_runtime:_refused_owner_verdict",
        refused_owner_verdict
    ),
    code!(
        "hermes_cli.gateway_runtime:_served_by_multiplexer",
        served_by_multiplexer
    ),
    code!("hermes_cli.gateway_runtime:_owner_pid", owner_pid),
    code!("hermes_cli.gateway_runtime:_refused", refused),
    code!(
        "hermes_cli.gateway_runtime:_missing_owner_verdict",
        missing_owner_verdict
    ),
    code!(
        "hermes_cli.gateway_runtime:discover_gateway_endpoint",
        discover_gateway_endpoint
    ),
    code!(
        "hermes_cli.gateway_runtime:_discover_gateway_endpoint",
        discover_gateway_endpoint_2
    ),
    code!("hermes_cli.gateway_runtime:_update_fenced", update_fenced),
    code!("hermes_cli.gateway_runtime:_fenced_verdict", fenced_verdict),
    code!(
        "hermes_cli.gateway_runtime:run_elsewhere_verdict",
        run_elsewhere_verdict
    ),
    code!(
        "hermes_cli.gateway_runtime:_observe_replacing_stale",
        observe_replacing_stale
    ),
    code!(
        "hermes_cli.gateway_runtime:_upgrade_sessions_only",
        upgrade_sessions_only
    ),
    code!(
        "hermes_cli.gateway_runtime:_owner_has_live_work",
        owner_has_live_work
    ),
    code!("hermes_cli.gateway_runtime:_spawn_mode", spawn_mode),
    code!(
        "hermes_cli.gateway_runtime:ensure_gateway_runtime",
        ensure_gateway_runtime
    ),
    code!(
        "hermes_cli.gateway_runtime:_ensure_gateway_runtime",
        ensure_gateway_runtime_2
    ),
];
