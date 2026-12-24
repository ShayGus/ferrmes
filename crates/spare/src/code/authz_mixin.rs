//! `gateway.authz_mixin` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.authz_mixin:GatewayAuthorizationMixin._routed_primary_adapter`
fn gateway_authorization_mixin_routed_primary_adapter(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let resolve_delivery_transport = world
            .look_up("gateway.delivery:resolve_delivery_transport")
            .await?;
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("platform"), Val::None]),
        )
        .await?;
        let profile = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([source.clone(), text("profile"), Val::None]),
                    )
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
        if platform.is_none()
            || !world.is_true(&profile).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_is_shared_bot_satellite",
                            Args::new([profile.clone(), platform.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if contains(
            world,
            &{
                let first_2 = world
                    .call(
                        &world
                            .call(&this, "_profile_adapters_map", Args::default())
                            .await?,
                        "get",
                        Args::new([profile.clone()]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            },
            &platform,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_default_bot_routes_to",
                        Args::new([source.clone(), profile.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let transport = world
            .call(
                &resolve_delivery_transport,
                "__call__",
                Args::new([
                    platform.clone(),
                    world.get(&this, "config").await?,
                    world
                        .call(&this, "_primary_adapters", Args::default())
                        .await?,
                ]),
            )
            .await?;
        Ok(if !transport.is_none() {
            world.get(&transport, "adapter").await?
        } else {
            Val::None
        })
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._names_receiving_bot`
fn gateway_authorization_mixin_names_receiving_bot(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let identity = locals.take("identity");
        if identity.is_none()
            || !(world
                .is_true(&world.get(&identity, "multiplexed").await?)
                .await?)
            || world
                .is_true(&world.get(&identity, "transport_inferred").await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let shared_listener_mirror_platforms = world
            .look_up("gateway.config:SHARED_LISTENER_MIRROR_PLATFORMS")
            .await?;
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("platform"), Val::None]),
                )
                .await?,
                text("value"),
                Val::None,
            ]),
        )
        .await?;
        Ok({
            let first_1 =
                Val::Bool(contains(world, &shared_listener_mirror_platforms, &platform).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &this,
                        "_restored_transport_trusted",
                        Args::new([source.clone(), identity.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._intake_adapter_for`
fn gateway_authorization_mixin_intake_adapter_for(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        if source.is_none() {
            return Ok(Val::None);
        }
        let owner = world
            .call(&this, "_transport_owner", Args::new([source.clone()]))
            .await?;
        if !owner.is_none() {
            return item(world, &owner, &Val::Int(0)).await;
        }
        if matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    source.clone(),
                    text("delivered_via_upstream_relay"),
                    Val::Bool(false)
                ])
            )
            .await?,
            Val::Bool(true)
        ) {
            return world
                .call(
                    &world
                        .call(&this, "_primary_adapters", Args::default())
                        .await?,
                    "get",
                    Args::new([world
                        .get(
                            &world.look_up("gateway.authz_mixin:Platform").await?,
                            "RELAY",
                        )
                        .await?]),
                )
                .await;
        }
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("platform"), Val::None]),
        )
        .await?;
        let identity_of = world
            .look_up("gateway.session_identity:identity_of")
            .await?;
        let identity = world
            .call(&identity_of, "__call__", Args::new([source.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_names_receiving_bot",
                        Args::new([source.clone(), identity.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(if world.is_true(&platform).await? {
                world
                    .call(
                        &world
                            .call(
                                &this,
                                "_adapters_for_profile",
                                Args::new([world.get(&identity, "transport_profile").await?]),
                            )
                            .await?,
                        "get",
                        Args::new([platform.clone()]),
                    )
                    .await?
            } else {
                Val::None
            });
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), text("config"), Val::None]),
                        )
                        .await?,
                        text("multiplex_profiles"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(if world.is_true(&platform).await? {
                world
                    .call(
                        &world
                            .call(&this, "_primary_adapters", Args::default())
                            .await?,
                        "get",
                        Args::new([platform.clone()]),
                    )
                    .await?
            } else {
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._delivery_adapter_for`
fn gateway_authorization_mixin_delivery_adapter_for(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        if source.is_none() {
            return Ok(Val::None);
        }
        let detached_route_of = world
            .look_up("gateway.session_detached:detached_route_of")
            .await?;
        let mut identity_of = Val::None;
        let mut identity = Val::None;
        let mut profile = Val::None;
        if world
            .is_true(
                &world
                    .call(&detached_route_of, "__call__", Args::new([source.clone()]))
                    .await?,
            )
            .await?
        {
            identity_of = world
                .look_up("gateway.session_identity:identity_of")
                .await?;
            identity = world
                .call(&identity_of, "__call__", Args::new([source.clone()]))
                .await?;
            profile = if !identity.is_none() {
                world.get(&identity, "runtime_profile").await?
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("profile"), Val::None]),
                )
                .await?
            };
            return world
                .call(
                    &world
                        .call(&this, "_adapters_for_profile", Args::new([profile.clone()]))
                        .await?,
                    "get",
                    Args::new([world
                        .get(
                            &world.look_up("gateway.authz_mixin:Platform").await?,
                            "LOCAL",
                        )
                        .await?]),
                )
                .await;
        }
        let mut adapter = world
            .call(&this, "_intake_adapter_for", Args::new([source.clone()]))
            .await?;
        if !adapter.is_none() {
            return Ok(adapter.clone());
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("platform"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("profile"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let platform = part_1;
        profile = part_2;
        identity_of = world
            .look_up("gateway.session_identity:identity_of")
            .await?;
        identity = world
            .call(&identity_of, "__call__", Args::new([source.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_names_receiving_bot",
                        Args::new([source.clone(), identity.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .call(
                    &this,
                    "_fronting_relay",
                    Args::new([
                        platform.clone(),
                        world.get(&identity, "transport_profile").await?,
                    ]),
                )
                .await;
        }
        adapter = {
            let first_3 = world
                .call(
                    &this,
                    "_authorization_adapter",
                    Args::new([platform.clone(), profile.clone()]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &this,
                        "_routed_primary_adapter",
                        Args::new([source.clone()]),
                    )
                    .await?
            }
        };
        Ok(if !adapter.is_none() {
            adapter.clone()
        } else {
            world
                .call(
                    &this,
                    "_fronting_relay",
                    Args::new([platform.clone(), profile.clone()]),
                )
                .await?
        })
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._fronting_relay`
fn gateway_authorization_mixin_fronting_relay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let profile = locals.take("profile");
        let adapters = world
            .call(&this, "_adapters_for_profile", Args::new([profile.clone()]))
            .await?;
        let config = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("config"), Val::None]),
        )
        .await?;
        if platform.is_none()
            || config.is_none()
            || (!contains(
                world,
                &adapters,
                &world
                    .get(
                        &world.look_up("gateway.authz_mixin:Platform").await?,
                        "RELAY",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let resolve_delivery_transport = world
            .look_up("gateway.delivery:resolve_delivery_transport")
            .await?;
        let transport = world
            .call(
                &resolve_delivery_transport,
                "__call__",
                Args::new([platform.clone(), config.clone(), adapters.clone()]),
            )
            .await?;
        Ok(if !transport.is_none() {
            world.get(&transport, "adapter").await?
        } else {
            Val::None
        })
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._authorization_home_for_source`
fn gateway_authorization_mixin_authorization_home_for_source(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let identity_of = world
            .look_up("gateway.session_identity:identity_of")
            .await?;
        let identity = world
            .call(&identity_of, "__call__", Args::new([source.clone()]))
            .await?;
        if !identity.is_none() {
            return Ok(
                if world
                    .is_true(&world.get(&identity, "multiplexed").await?)
                    .await?
                {
                    world.get(&identity, "authorization_home").await?
                } else {
                    Val::None
                },
            );
        }
        let stamped = call(
            world,
            "builtins:getattr",
            Args::new([
                source.clone(),
                text("_authorization_profile_home"),
                Val::None,
            ]),
        )
        .await?;
        if !stamped.is_none() {
            return call(
                world,
                "gateway.authz_mixin:Path",
                Args::new([stamped.clone()]),
            )
            .await;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), text("config"), Val::None]),
                        )
                        .await?,
                        text("multiplex_profiles"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let adapter = world
            .call(&this, "_delivery_adapter_for", Args::new([source.clone()]))
            .await?;
        if adapter.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_owning_profile",
                    Args::new([
                        adapter.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([source.clone(), text("platform"), Val::None]),
                        )
                        .await?,
                    ]),
                )
                .await?,
        )
        .await?;
        let _registered = part_1;
        let profile = part_2;
        if profile.is_none() {
            let get_process_hermes_home = world
                .look_up("hermes_constants:get_process_hermes_home")
                .await?;
            return world
                .call(&get_process_hermes_home, "__call__", Args::default())
                .await;
        }
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        world
            .call(&get_profile_dir, "__call__", Args::new([profile.clone()]))
            .await
    })
}

/// `gateway.authz_mixin:GatewayAuthorizationMixin._adapter_profile_for_source`
fn gateway_authorization_mixin_adapter_profile_for_source(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let owner = world
            .call(&this, "_transport_owner", Args::new([source.clone()]))
            .await?;
        if !owner.is_none() {
            return item(world, &owner, &Val::Int(1)).await;
        }
        let identity_of = world
            .look_up("gateway.session_identity:identity_of")
            .await?;
        let identity = world
            .call(&identity_of, "__call__", Args::new([source.clone()]))
            .await?;
        if !identity.is_none()
            && world
                .is_true(&world.get(&identity, "multiplexed").await?)
                .await?
        {
            return Ok(
                if equal(
                    world,
                    &world.get(&identity, "transport_profile").await?,
                    &text("default"),
                )
                .await?
                {
                    Val::None
                } else {
                    world.get(&identity, "transport_profile").await?
                },
            );
        }
        call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("profile"), Val::None]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._routed_primary_adapter",
        gateway_authorization_mixin_routed_primary_adapter
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._names_receiving_bot",
        gateway_authorization_mixin_names_receiving_bot
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._intake_adapter_for",
        gateway_authorization_mixin_intake_adapter_for
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._delivery_adapter_for",
        gateway_authorization_mixin_delivery_adapter_for
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._fronting_relay",
        gateway_authorization_mixin_fronting_relay
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._authorization_home_for_source",
        gateway_authorization_mixin_authorization_home_for_source
    ),
    code!(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_profile_for_source",
        gateway_authorization_mixin_adapter_profile_for_source
    ),
];
