//! `persistence.gateway.routing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.gateway.routing:route_namespace`
fn route_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        let parts = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = session_key.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        Ok(
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &parts, &Val::Int(0)).await?,
                    &text("agent"),
                )
                .await?)
                && world
                    .is_true(&item(world, &parts, &Val::Int(1)).await?)
                    .await?
            {
                item(world, &parts, &Val::Int(1)).await?
            } else {
                text("main")
            },
        )
    })
}

/// `persistence.gateway.routing:normalize_topic_profile_name`
fn normalize_topic_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = profile_name.clone();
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
        Ok(if world.is_true(&name).await? {
            name.clone()
        } else {
            text("default")
        })
    })
}

/// `persistence.gateway.routing:TopicAlreadyLinked.__init__`
fn topic_already_linked_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.gateway.routing:TopicAlreadyLinked"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("topic_binding"), session_id.clone()]),
            )
            .await?;
        world
            .set(
                &this,
                "args",
                Val::tuple([text("session is already linked to another Telegram topic")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.gateway.routing:GatewayRuntime.is_empty`
fn gateway_runtime_is_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            (world.get(&this, "provider").await?.is_none())
                && (world.get(&this, "base_url").await?.is_none())
                && (world.get(&this, "api_mode").await?.is_none()),
        ))
    })
}

/// `persistence.gateway.routing:_route`
fn route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let members = locals.take("members");
        let keep_falsy = locals.take("keep_falsy");
        let mut value = Val::None;
        let picked = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("persistence.gateway.routing:_ROUTE_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(world
                    .is_instance(
                        &{
                            value = world
                                .call(&members, "get", Args::new([key.clone()]))
                                .await?;
                            value.clone()
                        },
                        &world.name("builtins:str")?,
                    )
                    .await?
                    && (world.is_true(&keep_falsy).await? || world.is_true(&value).await?))
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        call(
            world,
            "persistence.gateway.routing:GatewayRuntime",
            Args::default().all_named(&picked, world).await?,
        )
        .await
    })
}

/// `persistence.gateway.routing:gateway_runtime`
fn gateway_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_config = locals.take("model_config");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let raw = {
            let first_1 = model_config.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let nested = world
            .call(&raw, "get", Args::new([text("gateway_runtime")]))
            .await?;
        let runtime = if world
            .is_instance(
                &nested,
                &world.look_up("persistence.gateway.routing:Mapping").await?,
            )
            .await?
        {
            nested.clone()
        } else {
            Val::None
        };
        if !runtime.is_none()
            && world
                .is_true(
                    &world
                        .call(&runtime, "get", Args::new([text("provider")]))
                        .await?,
                )
                .await?
        {
            return call(
                world,
                "persistence.gateway.routing:_route",
                Args::new([runtime.clone()]).with("keep_falsy", Val::Bool(true)),
            )
            .await;
        }
        let top_level = {
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("persistence.gateway.routing:_ROUTE_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key = thing_4;
                if !(world
                    .is_true(&world.call(&raw, "get", Args::new([key.clone()])).await?)
                    .await?)
                {
                    continue;
                }
                new_2.put(
                    key.clone(),
                    world.call(&raw, "get", Args::new([key.clone()])).await?,
                );
            }
            new_2.done()
        };
        let provider = world
            .call(
                &{
                    let first_5 = billing_provider.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&provider).await?
            && (!contains(
                world,
                &world
                    .look_up("persistence.gateway.routing:BARE_BILLING_PROVIDERS")
                    .await?,
                &world.call(&provider, "lower", Args::default()).await?,
            )
            .await?)
        {
            world
                .call(
                    &top_level,
                    "setdefault",
                    Args::new([text("provider"), provider.clone()]),
                )
                .await?;
        } else if (equal(
            world,
            &world.call(&provider, "lower", Args::default()).await?,
            &text("custom"),
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(&top_level, "get", Args::new([text("provider")]))
                        .await?,
                )
                .await?)
        {
            let base_url = world
                .call(
                    &{
                        let first_6 = billing_base_url.clone();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&base_url).await? {
                world
                    .call(
                        &top_level,
                        "setdefault",
                        Args::new([text("base_url"), base_url.clone()]),
                    )
                    .await?;
                put_item(world, &top_level, &text("provider"), text("custom")).await?;
            }
        }
        if world.is_true(&top_level).await? {
            return call(
                world,
                "persistence.gateway.routing:_route",
                Args::new([top_level.clone()]).with("keep_falsy", Val::Bool(false)),
            )
            .await;
        }
        if runtime.is_none() {
            return call(
                world,
                "persistence.gateway.routing:GatewayRuntime",
                Args::default(),
            )
            .await;
        }
        call(
            world,
            "persistence.gateway.routing:_route",
            Args::new([runtime.clone()]).with("keep_falsy", Val::Bool(true)),
        )
        .await
    })
}

/// `persistence.gateway.routing:resume_route`
fn resume_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_config = locals.take("model_config");
        let model = locals.take("model");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let mut config = NewDict::default().done();
        if world
            .is_instance(&model_config, &world.name("builtins:str")?)
            .await?
        {
            let mut parsed = Val::None;
            let mut done_1 = block(async {
                parsed = call(world, "json:loads", Args::new([model_config.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        parsed = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            config = if world
                .is_instance(
                    &parsed,
                    &world.look_up("persistence.gateway.routing:Mapping").await?,
                )
                .await?
            {
                parsed.clone()
            } else {
                NewDict::default().done()
            };
        } else if world
            .is_instance(
                &model_config,
                &world.look_up("persistence.gateway.routing:Mapping").await?,
            )
            .await?
        {
            config = model_config.clone();
        }
        let column = world
            .call(
                &{
                    let first_3 = model.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let picked = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&config, "get", Args::new([text("model")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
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
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&config, "get", Args::new([text("gateway_runtime")]))
                    .await?,
                world
                    .call(&config, "get", Args::new([text("browser_model_lock")]))
                    .await?,
            ]),
        )
        .await?;
        let nested = part_5;
        let lock = part_6;
        let mut chosen = Val::None;
        if world
            .is_instance(
                &nested,
                &world.look_up("persistence.gateway.routing:Mapping").await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&nested, "get", Args::new([text("provider")]))
                        .await?,
                )
                .await?
        {
            chosen = {
                let first_8 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_9 = world
                                    .call(&nested, "get", Args::new([text("model")]))
                                    .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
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
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    {
                        let first_7 = column.clone();
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            picked.clone()
                        }
                    }
                }
            };
        } else if world
            .is_instance(
                &lock,
                &world.look_up("persistence.gateway.routing:Mapping").await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&lock, "get", Args::new([text("confirmed")]))
                        .await?,
                )
                .await?
            && (equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_11 =
                                    world.call(&lock, "get", Args::new([text("model")])).await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &column,
            )
            .await?)
        {
            chosen = {
                let first_10 = column.clone();
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    picked.clone()
                }
            };
        } else {
            chosen = {
                let first_12 = picked.clone();
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    column.clone()
                }
            };
        }
        let same = Val::Bool(equal(world, &chosen, &column).await?);
        let route = call(
            world,
            "persistence.gateway.routing:gateway_runtime",
            Args::new([config.clone()])
                .with(
                    "billing_provider",
                    if world.is_true(&same).await? {
                        billing_provider.clone()
                    } else {
                        Val::None
                    },
                )
                .with(
                    "billing_base_url",
                    if world.is_true(&same).await? {
                        billing_base_url.clone()
                    } else {
                        Val::None
                    },
                ),
        )
        .await?;
        Ok(Val::tuple([chosen.clone(), route.clone()]))
    })
}

/// `persistence.gateway.routing:RoutingRepository.upsert_routing_entry`
fn routing_repository_upsert_routing_entry(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.replace_routing_entries`
fn routing_repository_replace_routing_entries(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.fence_retired_routes`
fn routing_repository_fence_retired_routes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.record_session_peer`
fn routing_repository_record_session_peer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.adopt_orphan`
fn routing_repository_adopt_orphan(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.prune_never_active`
fn routing_repository_prune_never_active(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.sweep_routing_entries_for_sessions`
fn routing_repository_sweep_routing_entries_for_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.prepare_topic_storage`
fn routing_repository_prepare_topic_storage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.enable_topic_mode`
fn routing_repository_enable_topic_mode(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.disable_topic_mode`
fn routing_repository_disable_topic_mode(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.delete_topic_binding`
fn routing_repository_delete_topic_binding(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.bind_topic`
fn routing_repository_bind_topic(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.route_retired`
fn routing_repository_route_retired(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.load_routing_entries`
fn routing_repository_load_routing_entries(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.routing_entry_for_session`
fn routing_repository_routing_entry_for_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.latest_session_for_peer`
fn routing_repository_latest_session_for_peer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.session_for_origin`
fn routing_repository_session_for_origin(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.orphaned_sessions`
fn routing_repository_orphaned_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.never_active_keyed_sessions`
fn routing_repository_never_active_keyed_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.is_topic_mode_enabled`
fn routing_repository_is_topic_mode_enabled(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.get_topic_binding`
fn routing_repository_get_topic_binding(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.list_topic_bindings_for_chat`
fn routing_repository_list_topic_bindings_for_chat(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.get_topic_binding_for_session`
fn routing_repository_get_topic_binding_for_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.routing:RoutingRepository.is_session_linked_to_topic`
fn routing_repository_is_session_linked_to_topic(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.gateway.routing:route_namespace",
        route_namespace
    ),
    code!(
        "persistence.gateway.routing:normalize_topic_profile_name",
        normalize_topic_profile_name
    ),
    code!(
        "persistence.gateway.routing:TopicAlreadyLinked.__init__",
        topic_already_linked_init
    ),
    code!(
        "persistence.gateway.routing:GatewayRuntime.is_empty",
        gateway_runtime_is_empty
    ),
    code!("persistence.gateway.routing:_route", route),
    code!(
        "persistence.gateway.routing:gateway_runtime",
        gateway_runtime
    ),
    code!("persistence.gateway.routing:resume_route", resume_route),
    code!(
        "persistence.gateway.routing:RoutingRepository.upsert_routing_entry",
        routing_repository_upsert_routing_entry
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.replace_routing_entries",
        routing_repository_replace_routing_entries
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.fence_retired_routes",
        routing_repository_fence_retired_routes
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.record_session_peer",
        routing_repository_record_session_peer
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.adopt_orphan",
        routing_repository_adopt_orphan
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.prune_never_active",
        routing_repository_prune_never_active
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.sweep_routing_entries_for_sessions",
        routing_repository_sweep_routing_entries_for_sessions
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.prepare_topic_storage",
        routing_repository_prepare_topic_storage
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.enable_topic_mode",
        routing_repository_enable_topic_mode
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.disable_topic_mode",
        routing_repository_disable_topic_mode
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.delete_topic_binding",
        routing_repository_delete_topic_binding
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.bind_topic",
        routing_repository_bind_topic
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.route_retired",
        routing_repository_route_retired
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.load_routing_entries",
        routing_repository_load_routing_entries
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.routing_entry_for_session",
        routing_repository_routing_entry_for_session
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.latest_session_for_peer",
        routing_repository_latest_session_for_peer
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.session_for_origin",
        routing_repository_session_for_origin
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.orphaned_sessions",
        routing_repository_orphaned_sessions
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.never_active_keyed_sessions",
        routing_repository_never_active_keyed_sessions
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.is_topic_mode_enabled",
        routing_repository_is_topic_mode_enabled
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.get_topic_binding",
        routing_repository_get_topic_binding
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.list_topic_bindings_for_chat",
        routing_repository_list_topic_bindings_for_chat
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.get_topic_binding_for_session",
        routing_repository_get_topic_binding_for_session
    ),
    code!(
        "persistence.gateway.routing:RoutingRepository.is_session_linked_to_topic",
        routing_repository_is_session_linked_to_topic
    ),
];
