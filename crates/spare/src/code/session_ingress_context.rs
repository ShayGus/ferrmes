//! `gateway.session_ingress_context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ingress_context:_relay_connector`
fn relay_connector(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let source = locals.take("source");
        let websocketrelaytransport = world
            .look_up("gateway.relay.ws_transport:WebSocketRelayTransport")
            .await?;
        let transport = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_transport"), Val::None]),
        )
        .await?;
        if !(world
            .is_instance(&transport, &websocketrelaytransport)
            .await?)
            || !(world
                .is_true(&world.get(&transport, "_gateway_id").await?)
                .await?)
            || !(world
                .is_true(&world.get(&transport, "_upgrade_secret").await?)
                .await?)
            || world
                .is_true(&world.get(&transport, "auth_revoked").await?)
                .await?
            || world
                .is_true(&world.get(&transport, "_closing").await?)
                .await?
            || (world.get(&transport, "_ws").await?.is_none())
            || (world
                .call(
                    &transport,
                    "descriptor_for_platform",
                    Args::new([world.get(&source, "platform.value").await?]),
                )
                .await?
                .is_none())
            || (world
                .call(
                    &transport,
                    "_bot_id_for",
                    Args::new([world.get(&source, "platform.value").await?]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let identity = call(
            world,
            "json:dumps",
            Args::new([list(vec![
                world.get(&transport, "_url").await?,
                world.get(&transport, "_gateway_id").await?,
                world.get(&transport, "_identities").await?,
            ])])
            .with("sort_keys", Val::Bool(true))
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        let connector = world
            .call(
                &call(
                    world,
                    "hmac:new",
                    Args::new([
                        world
                            .call(
                                &world.get(&transport, "_upgrade_secret").await?,
                                "encode",
                                Args::default(),
                            )
                            .await?,
                        world.call(&identity, "encode", Args::default()).await?,
                        world.look_up("hashlib:sha256").await?,
                    ]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        Ok(Val::tuple([transport.clone(), connector.clone()]))
    })
}

/// `gateway.session_ingress_context:reseal_relay`
fn reseal_relay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let source = locals.take("source");
        let provenance = locals.take("provenance");
        let sessionsource = world.look_up("gateway.session:SessionSource").await?;
        let stored = world
            .call(&sessionsource, "from_dict", Args::new([source.clone()]))
            .await?;
        world
            .set(
                &stored,
                "is_bot",
                item(world, &source, &text("is_bot")).await?,
            )
            .await?;
        let base = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&provenance, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!equal(world, &key, &text("relay")).await?) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        Ok({
            let new_6 = NewDict::default();
            new_6.all(&base, world).await?;
            new_6.put(
                text("relay"),
                call(
                    world,
                    "gateway.session_ingress_context:_relay_seal",
                    Args::new([
                        world.get(&adapter, "_transport").await?,
                        stored.clone(),
                        base.clone(),
                    ]),
                )
                .await?,
            );
            new_6.done()
        })
    })
}

/// `gateway.session_ingress_context:register_transport_home`
fn register_transport_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let profile = locals.take("profile");
        let home = locals.take("home");
        let mut homes = call(
            world,
            "builtins:getattr",
            Args::new([runner.clone(), text("_native_transport_homes"), Val::None]),
        )
        .await?;
        if homes.is_none() {
            let value_1 = NewDict::default().done();
            homes = value_1.clone();
            world
                .set(&runner, "_native_transport_homes", value_1.clone())
                .await?;
        }
        put_item(
            world,
            &homes,
            &profile,
            if !home.is_none() {
                world
                    .call(
                        &call(
                            world,
                            "gateway.session_ingress_context:Path",
                            Args::new([home.clone()]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            },
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_context:carry_callback`
fn carry_callback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let rewritten = locals.take("rewritten");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("gateway.session_ingress_context:_callback")
                    .await?,
                world
                    .look_up("gateway.session_ingress_context:_relay_callback")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let bound_var = thing_2;
            let bound = world.call(&bound_var, "get", Args::default()).await?;
            if !bound.is_none()
                && (is_same(&item(world, &bound, &Val::Int(1)).await?, &event))
                && (is_same(
                    &world.get(&rewritten, "source").await?,
                    &world.get(&event, "source").await?,
                ))
            {
                if is_same(
                    &bound_var,
                    &world
                        .look_up("gateway.session_ingress_context:_relay_callback")
                        .await?,
                ) {
                    world
                        .set(
                            &rewritten,
                            "_relay_arrival",
                            world.get(&event, "_relay_arrival").await?,
                        )
                        .await?;
                }
                world
                    .call(
                        &bound_var,
                        "set",
                        Args::new([Val::tuple({
                            let mut all_3 = Vec::new();
                            all_3.push(item(world, &bound, &Val::Int(0)).await?);
                            all_3.push(rewritten.clone());
                            all_3.extend(
                                world
                                    .items(
                                        &item(
                                            world,
                                            &bound,
                                            &slice(world, Val::Int(2), Val::None, Val::None)
                                                .await?,
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_3
                        })]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_context:_runtime_profile`
fn runtime_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let source = locals.take("source");
        let profile = locals.take("profile");
        let owner_name = locals.take("owner_name");
        let homes = locals.take("homes");
        let relay = locals.take("relay");
        let matches = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.get(&runner, "config.profile_routes").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let route = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &route,
                                "matches",
                                Args::new([world.get(&source, "platform.value").await?])
                                    .with("guild_id", world.get(&source, "scope_id").await?)
                                    .with("chat_id", world.get(&source, "chat_id").await?)
                                    .with("thread_id", world.get(&source, "thread_id").await?)
                                    .with(
                                        "parent_chat_id",
                                        world.get(&source, "parent_chat_id").await?,
                                    )
                                    .with("adapter_profile", profile.clone())
                                    .with("user_id", world.get(&source, "user_id").await?),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(route.clone());
            }
            all_1
        });
        if world.is_true(&world.get(&source, "profile").await?).await?
            && (contains(
                world,
                &world
                    .look_up("gateway.session_ingress_context:_PREFIX_PRODUCERS")
                    .await?,
                &world.get(&source, "platform.value").await?,
            )
            .await?)
        {
            return world.get(&source, "profile").await;
        }
        if world.is_true(&matches).await? {
            let rank = call(
                world,
                "builtins:max",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &matches).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let route = thing_6;
                        all_4.push(world.get(&route, "specificity").await?);
                    }
                    all_4
                })]),
            )
            .await?;
            let best = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &matches).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let route = thing_9;
                    if !(equal(world, &world.get(&route, "specificity").await?, &rank).await?) {
                        continue;
                    }
                    all_7.push(route.clone());
                }
                all_7
            });
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([best.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_context:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            return world
                .get(&item(world, &best, &Val::Int(0)).await?, "profile")
                .await;
        }
        if world.is_true(&relay).await?
            && profile.is_none()
            && (contains(world, &homes, &world.get(&source, "profile").await?).await?)
        {
            return world.get(&source, "profile").await;
        }
        Ok(owner_name.clone())
    })
}

/// `gateway.session_ingress_context:capture_provenance`
fn capture_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let context = world
            .call(
                &world
                    .look_up("gateway.session_ingress_context:_callback")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if context.is_none()
            || (!is_same(&item(world, &context, &Val::Int(0)).await?, &runner))
            || (!is_same(&item(world, &context, &Val::Int(1)).await?, &event))
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "gateway.session_ingress_context:_binding",
                Args::new([
                    runner.clone(),
                    world.get(&event, "source").await?,
                    item(world, &context, &Val::Int(3)).await?,
                ]),
            )
            .await?,
        )
        .await?;
        let adapter = part_1;
        let home = part_2;
        let _unused = part_3;
        let provenance = part_4;
        let mut owner = Val::None;
        if world
            .is_true(
                &world
                    .get(&event, "source.delivered_via_upstream_relay")
                    .await?,
            )
            .await?
        {
            let delivery = world
                .call(
                    &world
                        .look_up("gateway.session_ingress_context:_relay_callback")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?;
            if delivery.is_none()
                || (!is_same(
                    &item(world, &delivery, &Val::Int(0)).await?,
                    &world.get(&adapter, "_transport").await?,
                ))
                || (!is_same(&item(world, &delivery, &Val::Int(1)).await?, &event))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_context:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            owner = Val::tuple([adapter.clone(), item(world, &context, &Val::Int(3)).await?]);
        } else {
            owner = world
                .call(
                    &runner,
                    "_transport_owner",
                    Args::new([world.get(&event, "source").await?]),
                )
                .await?;
        }
        if owner.is_none()
            || (!is_same(&item(world, &owner, &Val::Int(0)).await?, &adapter))
            || (!equal(world, &home, &item(world, &context, &Val::Int(2)).await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        Ok(provenance.clone())
    })
}

/// `gateway.session_ingress_context:reauthorize_roles`
fn reauthorize_roles(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let source = locals.take("source");
        let provenance = locals.take("provenance");
        if !(world
            .is_true(&world.get(&source, "role_authorized").await?)
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), Val::Bool(false)]));
        }
        if provenance.is_none()
            || world
                .is_true(&world.get(&source, "delivered_via_upstream_relay").await?)
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ingress_context:restore_provenance",
            Args::new([runner.clone(), source.clone(), provenance.clone()]),
        )
        .await?;
        let adapter = world
            .call(&runner, "_adapter_for_source", Args::new([source.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &runner,
                        "_is_user_authorized_for_source",
                        Args::new([source.clone()])
                            .with("allow_adapter_delegation", Val::Bool(false)),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::tuple([Val::Bool(true), Val::Bool(false)]));
        }
        let check = call(
            world,
            "builtins:getattr",
            Args::new([
                call(world, "builtins:type", Args::new([adapter.clone()])).await?,
                text("reauthorize_native_roles"),
                Val::None,
            ]),
        )
        .await?;
        if check.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let prepared_profile_runtime_scope = world
            .look_up("gateway.profile_scope_prefetch:prepared_profile_runtime_scope")
            .await?;
        let mut allowed = Val::None;
        let scope_1 = world
            .call(
                &prepared_profile_runtime_scope,
                "__call__",
                Args::new([call(
                    world,
                    "gateway.session_ingress_context:Path",
                    Args::new([item(world, &provenance, &text("transport_home")).await?]),
                )
                .await?]),
            )
            .await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            allowed = world
                .wait(
                    world
                        .call(
                            &check,
                            "__call__",
                            Args::new([adapter.clone(), source.clone()]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "gateway.session_ingress_context:restore_provenance",
            Args::new([runner.clone(), source.clone(), provenance.clone()]),
        )
        .await?;
        if !is_same(
            &world
                .call(&runner, "_adapter_for_source", Args::new([source.clone()]))
                .await?,
            &adapter,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if !matches!(allowed.clone(), Val::Bool(true)) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_context:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([Val::Bool(true), Val::Bool(true)]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_ingress_context:_relay_connector",
        relay_connector
    ),
    code!("gateway.session_ingress_context:reseal_relay", reseal_relay),
    code!(
        "gateway.session_ingress_context:register_transport_home",
        register_transport_home
    ),
    code!(
        "gateway.session_ingress_context:carry_callback",
        carry_callback
    ),
    code!(
        "gateway.session_ingress_context:_runtime_profile",
        runtime_profile
    ),
    code!(
        "gateway.session_ingress_context:capture_provenance",
        capture_provenance
    ),
    code!(
        "gateway.session_ingress_context:reauthorize_roles",
        reauthorize_roles
    ),
];
