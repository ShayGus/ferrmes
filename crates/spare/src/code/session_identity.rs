//! `gateway.session_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_identity:canonical_identity`
fn canonical_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let runner = locals.take("runner");
        let adapter = locals.take("adapter");
        let transport_profile = locals.take("transport_profile");
        let primary_home = locals.take("primary_home");
        let identity = call(
            world,
            "gateway.session_identity:identity_of",
            Args::new([source.clone()]),
        )
        .await?;
        if !identity.is_none() {
            return Ok(identity.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_identity:resolve_identity",
                    Args::new([source.clone()])
                        .with("runner", runner.clone())
                        .with("adapter", adapter.clone())
                        .with("transport_profile", transport_profile.clone())
                        .with("primary_home", primary_home.clone()),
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
                &world
                    .look_up("gateway.session_identity:IdentityUnresolved")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_identity:logger").await?,
                            "debug",
                            Args::new([text("identity unresolved: %s"), exc.clone()]),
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

/// `gateway.session_identity:resolve_identity`
fn resolve_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let runner = locals.take("runner");
        let mut adapter = locals.take("adapter");
        let transport_profile = locals.take("transport_profile");
        let primary_home = locals.take("primary_home");
        let profilerouterejected = world
            .look_up("gateway.profile_routing:ProfileRouteRejected")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        let multiplexed = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([runner.clone(), text("config"), Val::None]),
                    )
                    .await?,
                    text("multiplex_profiles"),
                    Val::Bool(false),
                ]),
            )
            .await?]),
        )
        .await?;
        let mut primary_profile = call(
            world,
            "gateway.session_identity:_name",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([runner.clone(), text("_primary_profile_name"), Val::None]),
            )
            .await?]),
        )
        .await?;
        if primary_profile.is_none() {
            let active = call(
                world,
                "builtins:getattr",
                Args::new([runner.clone(), text("_active_profile_name"), Val::None]),
            )
            .await?;
            primary_profile = {
                let first_1 = if world
                    .is_true(&call(world, "builtins:callable", Args::new([active.clone()])).await?)
                    .await?
                {
                    call(
                        world,
                        "gateway.session_identity:_name",
                        Args::new([world.call(&active, "__call__", Args::default()).await?]),
                    )
                    .await?
                } else {
                    Val::None
                };
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("default")
                }
            };
        }
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("platform"), Val::None]),
        )
        .await?;
        let mut owner_profile = Val::None;
        if adapter.is_none() {
            let owner = world
                .call(&runner, "_transport_owner", Args::new([source.clone()]))
                .await?;
            if !owner.is_none() {
                let [part_2, part_3] = unpack(world, &owner).await?;
                adapter = part_2;
                owner_profile = part_3;
            }
        } else {
            if call(
                world,
                "builtins:getattr",
                Args::new([source.clone(), text("_transport_adapter_ref"), Val::None]),
            )
            .await?
            .is_none()
            {
                world
                    .set(
                        &source,
                        "_transport_adapter_ref",
                        call(world, "weakref:ref", Args::new([adapter.clone()])).await?,
                    )
                    .await?;
            }
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &runner,
                        "_owning_profile",
                        Args::new([adapter.clone(), platform.clone()]),
                    )
                    .await?,
            )
            .await?;
            let _registered = part_4;
            owner_profile = part_5;
        }
        let transport_name = {
            let first_7 = call(
                world,
                "gateway.session_identity:_name",
                Args::new([transport_profile.clone()]),
            )
            .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = call(
                        world,
                        "gateway.session_identity:_name",
                        Args::new([owner_profile.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        primary_profile.clone()
                    }
                }
            }
        };
        let transport_inferred = Val::Bool(
            adapter.is_none()
                && (call(
                    world,
                    "gateway.session_identity:_name",
                    Args::new([transport_profile.clone()]),
                )
                .await?
                .is_none())
                && (call(
                    world,
                    "gateway.session_identity:_name",
                    Args::new([owner_profile.clone()]),
                )
                .await?
                .is_none()),
        );
        let transport_ref = if !adapter.is_none() {
            call(world, "weakref:ref", Args::new([adapter.clone()])).await?
        } else {
            Val::None
        };
        let mut identity = Val::None;
        if !world.is_true(&multiplexed).await? {
            let home = call(
                world,
                "gateway.session_identity:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?;
            identity = call(
                world,
                "gateway.session_identity:RoutingIdentity",
                Args::default()
                    .with("transport_profile", primary_profile.clone())
                    .with("runtime_profile", primary_profile.clone())
                    .with("authorization_home", home.clone())
                    .with("runtime_home", home.clone())
                    .with("multiplexed", Val::Bool(false))
                    .with("transport", transport_ref.clone()),
            )
            .await?;
            call(
                world,
                "builtins:setattr",
                Args::new([
                    source.clone(),
                    world
                        .look_up("gateway.session_identity:_IDENTITY_ATTR")
                        .await?,
                    identity.clone(),
                ]),
            )
            .await?;
            return Ok(identity.clone());
        }
        let mut authorization_home = Val::None;
        if equal(world, &transport_name, &primary_profile).await? {
            authorization_home = if !primary_home.is_none() {
                call(
                    world,
                    "gateway.session_identity:Path",
                    Args::new([primary_home.clone()]),
                )
                .await?
            } else {
                call(
                    world,
                    "gateway.session_identity:Path",
                    Args::new([world
                        .call(&get_process_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?
            };
        } else {
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            authorization_home = world
                .call(
                    &get_profile_dir,
                    "__call__",
                    Args::new([transport_name.clone()]),
                )
                .await?;
        }
        world
            .set(
                &source,
                "_authorization_profile_home",
                authorization_home.clone(),
            )
            .await?;
        let where_ = {
            let mut shown_8 = String::new();
            shown_8 += &shown(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([platform.clone(), text("value"), platform.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("/");
            shown_8 += &shown(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("chat_id"), text("")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_8)
        };
        if matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    source.clone(),
                    text("profile_route_rejected"),
                    Val::Bool(false)
                ])
            )
            .await?,
            Val::Bool(true)
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_identity:IdentityUnresolved",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9 += &shown(world, &where_, ' ', "").await?;
                        shown_9.push_str(": profile route rejected");
                        Val::from(shown_9)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut exc = Val::None;
        if call(
            world,
            "gateway.session_identity:_name",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([source.clone(), text("profile"), Val::None]),
            )
            .await?]),
        )
        .await?
        .is_none()
        {
            let adapter_profile = if equal(world, &transport_name, &primary_profile).await? {
                Val::None
            } else {
                transport_name.clone()
            };
            let mut routed = Val::None;
            let mut done_10 = block(async {
                routed = if adapter_profile.is_none() {
                    world
                        .call(
                            &runner,
                            "_profile_name_for_source",
                            Args::new([source.clone()]),
                        )
                        .await?
                } else {
                    world
                        .call(
                            &runner,
                            "_profile_name_for_source",
                            Args::new([source.clone()])
                                .with("adapter_profile", adapter_profile.clone()),
                        )
                        .await?
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &profilerouterejected).await? {
                    exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        world
                            .set(&source, "profile_route_rejected", Val::Bool(true))
                            .await?;
                        world
                            .set(
                                &source,
                                "_rejected_route_profile",
                                world.get(&exc, "profile").await?,
                            )
                            .await?;
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_identity:IdentityUnresolved",
                                Args::new([{
                                    let mut shown_12 = String::new();
                                    shown_12 += &shown(world, &where_, ' ', "").await?;
                                    shown_12.push_str(": ");
                                    shown_12 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_12)
                                }]),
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
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world
                .set(&source, "profile", {
                    let first_13 = routed.clone();
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        adapter_profile.clone()
                    }
                })
                .await?;
        }
        let runtime_name = {
            let first_14 = call(
                world,
                "gateway.session_identity:_name",
                Args::new([world.get(&source, "profile").await?]),
            )
            .await?;
            if world.is_true(&first_14).await? {
                first_14
            } else {
                primary_profile.clone()
            }
        };
        let mut runtime_home = Val::None;
        let mut done_15 = block(async {
            runtime_home = if equal(world, &runtime_name, &transport_name).await? {
                authorization_home.clone()
            } else {
                call(
                    world,
                    "gateway.session_identity:Path",
                    Args::new([world
                        .call(
                            &runner,
                            "_resolve_profile_home_for_source",
                            Args::new([source.clone()]),
                        )
                        .await?]),
                )
                .await?
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_15 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &profilerouterejected).await? {
                exc = Val::from(error_16.clone());
                done_15 = block(async {
                    world
                        .set(&source, "profile_route_rejected", Val::Bool(true))
                        .await?;
                    world
                        .set(
                            &source,
                            "_rejected_route_profile",
                            world.get(&exc, "profile").await?,
                        )
                        .await?;
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_identity:IdentityUnresolved",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17 += &shown(world, &where_, ' ', "").await?;
                                shown_17.push_str(": ");
                                shown_17 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_17)
                            }]),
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
        identity = call(
            world,
            "gateway.session_identity:RoutingIdentity",
            Args::default()
                .with("transport_profile", transport_name.clone())
                .with("runtime_profile", runtime_name.clone())
                .with("authorization_home", authorization_home.clone())
                .with("runtime_home", runtime_home.clone())
                .with("multiplexed", Val::Bool(true))
                .with("transport", transport_ref.clone())
                .with("transport_inferred", transport_inferred.clone()),
        )
        .await?;
        call(
            world,
            "builtins:setattr",
            Args::new([
                source.clone(),
                world
                    .look_up("gateway.session_identity:_IDENTITY_ATTR")
                    .await?,
                identity.clone(),
            ]),
        )
        .await?;
        Ok(identity.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_identity:canonical_identity",
        canonical_identity
    ),
    code!(
        "gateway.session_identity:resolve_identity",
        resolve_identity
    ),
];
