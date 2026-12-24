//! `cron.scheduler_preflight` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_preflight:cron_default_provider`
fn cron_default_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let cron = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&cfg, "get", Args::new([text("cron")])).await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&cron, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&cron, "get", Args::new([text("model_provider")]))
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
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `cron.scheduler_preflight:primary_routes_pass`
fn primary_routes_pass(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let shared = call(
            world,
            "cron.scheduler_preflight:_RoutePass",
            Args::default(),
        )
        .await?;
        let token = world
            .call(
                &world
                    .look_up("cron.scheduler_preflight:_ROUTE_PASS")
                    .await?,
                "set",
                Args::new([shared.clone()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world.set(&shared, "open", Val::Bool(false)).await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler_preflight:_ROUTE_PASS")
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

/// `cron.scheduler_preflight:_resolved_profile_dir`
fn resolved_profile_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut done_1 = block(async {
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.look_up("cron.scheduler_preflight:_sched").await?,
                                        "Path",
                                        Args::new([world
                                            .call(
                                                &get_profile_dir,
                                                "__call__",
                                                Args::new([name.clone()]),
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.scheduler_preflight:_primary_route_tables_for_current_home`
fn primary_route_tables_for_current_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let primary_home = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            let current_home = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &world.look_up("cron.scheduler_preflight:_sched").await?,
                                    "Path",
                                    Args::new([world
                                        .call(&get_hermes_home, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?;
            if equal(
                world,
                &world
                    .call(
                        &world
                            .call(&primary_home, "expanduser", Args::default())
                            .await?,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
                    )
                    .await?,
                &current_home,
            )
            .await?
            {
                return Ok(Flow::Return(Val::tuple([list(vec![]), list(vec![])])));
            }
            let mut shared = world
                .call(
                    &world
                        .look_up("cron.scheduler_preflight:_ROUTE_PASS")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?;
            let mut routes = Val::None;
            if shared.is_none() || !(world.is_true(&world.get(&shared, "open").await?).await?) {
                let [part_2, part_3] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "cron.scheduler_preflight:_primary_routes",
                            Args::new([primary_home.clone()]),
                        )
                        .await?,
                        call(
                            world,
                            "cron.scheduler_preflight:_RoutePass",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?;
                routes = part_2;
                shared = part_3;
            } else {
                routes = world.get(&shared, "routes").await?;
            }
            if routes.is_none() {
                let mut done_4 = block(async {
                    routes = call(
                        world,
                        "cron.scheduler_preflight:_primary_routes",
                        Args::new([primary_home.clone()]).with("strict_managed", Val::Bool(true)),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                        done_4 = block(async {
                            routes = world.get(&shared, "routes").await?;
                            if routes.is_none() {
                                let mut done_6 = block(async {
                                    routes = call(
                                        world,
                                        "cron.scheduler_preflight:_primary_routes",
                                        Args::new([primary_home.clone()]),
                                    )
                                    .await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                if let Err(error_7) = &done_6 {
                                    let error_7 = error_7.clone();
                                    if takes(world, &error_7, &world.name("builtins:Exception")?)
                                        .await?
                                    {
                                        done_6 = block(async {
                                            routes = world.get(&shared, "routes").await?;
                                            if routes.is_none() {
                                                return Err(error_7.clone());
                                            }
                                            Ok(Flow::Next)
                                        })
                                        .await;
                                    }
                                } else if matches!(done_6, Ok(Flow::Next)) {
                                    done_6 = block(async {
                                        let scope_8 = world.get(&shared, "lock").await?;
                                        enter(world, &scope_8).await?;
                                        let done_9 = block(async {
                                            routes =
                                                if world.get(&shared, "routes").await?.is_none() {
                                                    routes.clone()
                                                } else {
                                                    world.get(&shared, "routes").await?
                                                };
                                            Ok(Flow::Next)
                                        })
                                        .await;
                                        match leave(world, &scope_8, done_9).await? {
                                            Flow::Next => {}
                                            flow @ Flow::Return(_) => return Ok(flow),
                                            flow => return Ok(flow),
                                        }
                                        Ok(Flow::Next)
                                    })
                                    .await;
                                }
                                match done_6? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                } else if matches!(done_4, Ok(Flow::Next)) {
                    done_4 = block(async {
                        let scope_10 = world.get(&shared, "lock").await?;
                        enter(world, &scope_10).await?;
                        let done_11 = block(async {
                            if world.get(&shared, "routes").await?.is_none() {
                                world.set(&shared, "routes", routes.clone()).await?;
                            }
                            routes = world.get(&shared, "routes").await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_10, done_11).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            return Ok(Flow::Return(Val::tuple([
                list({
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &routes).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let route = thing_14;
                        if !(world.is_true(&world.get(&route, "enabled").await?).await?
                            && (equal(
                                world,
                                &world
                                    .call(
                                        &shared,
                                        "profile_dir",
                                        Args::new([world.get(&route, "profile").await?]),
                                    )
                                    .await?,
                                &current_home,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_12.push(route.clone());
                    }
                    all_12
                }),
                list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(world, &routes).await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let route = thing_17;
                        if !(world.is_true(&world.get(&route, "enabled").await?).await?
                            && (world.get(&route, "bot_profile").await?.is_none()))
                        {
                            continue;
                        }
                        all_15.push(route.clone());
                    }
                    all_15
                }),
            ])));
        })
        .await;
        if let Err(error_18) = &done_1 {
            let error_18 = error_18.clone();
            if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_preflight:logger").await?,
                            "debug",
                            Args::new([text("primary-gateway profile-route lookup unavailable")])
                                .with("exc_info", error_18.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([list(vec![]), Val::None])));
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

/// `cron.scheduler_preflight:_primary_routes`
fn primary_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let primary_home = locals.take("primary_home");
        let strict_managed = locals.take("strict_managed");
        let read_yaml_layers = world
            .look_up("gateway.config_loader:read_yaml_layers")
            .await?;
        let bind_state = world.look_up("agent.runtime_scope:bind_state").await?;
        let scope_for_profile = world
            .look_up("agent.runtime_scope:scope_for_profile")
            .await?;
        let mut layered = Val::None;
        let scope_1 = world
            .call(
                &bind_state,
                "__call__",
                Args::new([world
                    .call(
                        &scope_for_profile,
                        "__call__",
                        Args::new([primary_home.clone()]),
                    )
                    .await?])
                .with("hydrate_secrets", Val::Bool(false))
                .with("terminal", Val::Bool(false))
                .with(
                    "stamp_home",
                    Val::Bool(
                        !(world
                            .is_true(
                                &call(
                                    world,
                                    "cron.scheduler_preflight:is_process_home",
                                    Args::new([primary_home.clone()]),
                                )
                                .await?,
                            )
                            .await?),
                    ),
                ),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            layered = world
                .call(
                    &read_yaml_layers,
                    "__call__",
                    Args::new([world
                        .call(&primary_home, "expanduser", Args::default())
                        .await?])
                    .with("strict_managed", strict_managed.clone()),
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
        let mut routes_raw = world
            .call(&layered, "get", Args::new([text("profile_routes")]))
            .await?;
        if routes_raw.is_none()
            && world
                .is_instance(
                    &world
                        .call(&layered, "get", Args::new([text("gateway")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
        {
            routes_raw = world
                .call(
                    &item(world, &layered, &text("gateway")).await?,
                    "get",
                    Args::new([text("profile_routes")]),
                )
                .await?;
        }
        if !(world
            .is_instance(&routes_raw, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let parse_profile_routes = world
            .look_up("gateway.profile_routing:parse_profile_routes")
            .await?;
        world
            .call(
                &parse_profile_routes,
                "__call__",
                Args::new([routes_raw.clone()]),
            )
            .await
    })
}

/// `cron.scheduler_preflight:SharedRouteAdapters._live_owned`
fn shared_route_adapters_live_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owned = if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([world.get(&this, "_owned").await?]),
                )
                .await?,
            )
            .await?
        {
            world.call(&this, "_owned", Args::default()).await?
        } else {
            world.get(&this, "_owned").await?
        };
        Ok(if !owned.is_none() {
            owned.clone()
        } else {
            Val::tuple([])
        })
    })
}

/// `cron.scheduler_preflight:SharedRouteAdapters.owns`
fn shared_route_adapters_owns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let platform_key = call(
            world,
            "cron.scheduler_preflight:_platform_key",
            Args::new([platform.clone()]),
        )
        .await?;
        if equal(world, &platform_key, &text("local")).await? {
            return Ok(Val::Bool(false));
        }
        let own = world.call(&this, "_live_own", Args::default()).await?;
        if world.is_true(&own).await?
            && ((contains(world, &own, &platform).await?) || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.scheduler_preflight:_snapshot",
                        Args::new([own.clone()]),
                    )
                    .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if (equal(
                        world,
                        &call(
                            world,
                            "cron.scheduler_preflight:_platform_key",
                            Args::new([p.clone()]),
                        )
                        .await?,
                        &platform_key,
                    )
                    .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(Val::Bool(true));
        }
        let owned = world.call(&this, "_live_owned", Args::default()).await?;
        Ok({
            let first_10 = call(world, "builtins:bool", Args::new([owned.clone()])).await?;
            if world.is_true(&first_10).await? {
                {
                    let first_9 = Val::Bool(contains(world, &owned, &platform).await?);
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::Bool({
                            let mut found_5 = false;
                            let mut each_7 = Each::of(
                                world,
                                &call(
                                    world,
                                    "cron.scheduler_preflight:_snapshot",
                                    Args::new([owned.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                                let p = thing_8;
                                if (equal(
                                    world,
                                    &call(
                                        world,
                                        "cron.scheduler_preflight:_platform_key",
                                        Args::new([p.clone()]),
                                    )
                                    .await?,
                                    &platform_key,
                                )
                                .await?)
                                {
                                    found_5 = true;
                                    break 'search_6;
                                }
                            }
                            found_5
                        })
                    }
                }
            } else {
                first_10
            }
        })
    })
}

/// `cron.scheduler_preflight:SharedRouteAdapters.serves`
fn shared_route_adapters_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let target = locals.take("target");
        if !world.is_true(&target).await?
            || (world.get(&this, "_dispatch_routes").await?.is_none())
            || world
                .is_true(
                    &world
                        .call(&this, "owns", Args::new([platform.clone()]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let platform_key = call(
            world,
            "cron.scheduler_preflight:_platform_key",
            Args::new([platform.clone()]),
        )
        .await?;
        let chat_id = {
            let first_1 = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_2 = world
                        .call(&target, "get", Args::new([text("chat_id")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        let mut thread_id = world
            .call(&target, "get", Args::new([text("thread_id")]))
            .await?;
        thread_id = if world.is_true(&thread_id).await? {
            call(world, "builtins:str", Args::new([thread_id.clone()])).await?
        } else {
            Val::None
        };
        let thread_escapes = {
            let first_3 = call(world, "builtins:bool", Args::new([thread_id.clone()])).await?;
            if world.is_true(&first_3).await? {
                Val::Bool(
                    !contains(
                        world,
                        &world
                            .look_up("cron.scheduler_preflight:_CHAT_SCOPED_THREAD_PLATFORMS")
                            .await?,
                        &platform_key,
                    )
                    .await?,
                )
            } else {
                first_3
            }
        };
        let mut each_4 = Each::of(world, &world.get(&this, "_routes").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let route = thing_5;
            if !equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&route, "platform").await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &platform_key,
            )
            .await?
            {
                continue;
            }
            if !(world.is_true(&world.get(&route, "chat_id").await?).await?
                || world
                    .is_true(&world.get(&route, "thread_id").await?)
                    .await?
                || world.is_true(&world.get(&route, "user_id").await?).await?)
            {
                continue;
            }
            if world.is_true(&thread_escapes).await?
                && (!equal(world, &world.get(&route, "thread_id").await?, &thread_id).await?)
            {
                continue;
            }
            let route_user_id = if world.is_true(&world.get(&route, "user_id").await?).await?
                && (equal(world, &platform_key, &text("telegram")).await?)
            {
                call(world, "builtins:str", Args::new([chat_id.clone()])).await?
            } else {
                Val::None
            };
            let matched = call(
                world,
                "builtins:dict",
                Args::default()
                    .with("guild_id", world.get(&route, "guild_id").await?)
                    .with("chat_id", chat_id.clone())
                    .with("thread_id", thread_id.clone())
                    .with("user_id", route_user_id.clone()),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &route,
                            "matches",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&route, "platform").await?]),
                            )
                            .await?])
                            .all_named(&matched, world)
                            .await?,
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            if equal(
                world,
                &world
                    .get(
                        &world
                            .call(
                                &this,
                                "_dispatch_winner",
                                Args::new([route.clone(), matched.clone(), platform_key.clone()]),
                            )
                            .await?,
                        "profile",
                    )
                    .await?,
                &world.get(&route, "profile").await?,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.scheduler_preflight:shared_route_adapters_for_current_home`
fn shared_route_adapters_for_current_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let primary_adapters = locals.take("primary_adapters");
        let own_adapters = locals.take("own_adapters");
        let owned = locals.take("owned");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_preflight:_primary_route_tables_for_current_home",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let routes = part_1;
        let dispatch_routes = part_2;
        call(
            world,
            "cron.scheduler_preflight:SharedRouteAdapters",
            Args::new([primary_adapters.clone(), routes.clone()])
                .with("dispatch_routes", dispatch_routes.clone())
                .with("own_adapters", own_adapters.clone())
                .with("owned", owned.clone()),
        )
        .await
    })
}

/// `cron.scheduler_preflight:cron_delivery_adapters`
fn cron_delivery_adapters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let own_adapters = locals.take("own_adapters");
        let owned = locals.take("owned");
        let primary_adapters = locals.take("primary_adapters");
        if !world.is_true(&primary_adapters).await? {
            return call(
                world,
                "cron.scheduler_preflight:_resolve_own_adapters",
                Args::new([own_adapters.clone()]),
            )
            .await;
        }
        let shared = call(
            world,
            "cron.scheduler_preflight:shared_route_adapters_for_current_home",
            Args::new([primary_adapters.clone()])
                .with("own_adapters", own_adapters.clone())
                .with("owned", owned.clone()),
        )
        .await?;
        Ok(if world.is_true(&shared).await? {
            shared.clone()
        } else {
            call(
                world,
                "cron.scheduler_preflight:_resolve_own_adapters",
                Args::new([own_adapters.clone()]),
            )
            .await?
        })
    })
}

/// `cron.scheduler_preflight:has_credential_platform`
fn has_credential_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapters = locals.take("adapters");
        let owned = locals.take("owned");
        Ok({
            let first_6 = call(world, "builtins:bool", Args::new([owned.clone()])).await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &{
                        let first_5 = adapters.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let platform = thing_4;
                        if (!equal(
                            world,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([platform.clone(), text("value"), platform.clone()]),
                            )
                            .await?,
                            &text("local"),
                        )
                        .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            }
        })
    })
}

/// `cron.scheduler_preflight:shared_route_serves`
fn shared_route_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_preflight:_primary_route_tables_for_current_home",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let routes = part_1;
        let dispatch_routes = part_2;
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "cron.scheduler_preflight:SharedRouteAdapters",
                            Args::new([NewDict::default().done(), routes.clone()])
                                .with("dispatch_routes", dispatch_routes.clone()),
                        )
                        .await?,
                        "serves",
                        Args::new([
                            item(world, &target, &text("platform")).await?,
                            target.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut connected = Val::None;
        let mut done_3 = block(async {
            let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
            connected = world
                .call(
                    &world
                        .call(&load_gateway_config, "__call__", Args::default())
                        .await?,
                    "get_connected_platforms",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_preflight:logger").await?,
                            "debug",
                            Args::new([text("shared-route check: gateway config unavailable")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let platform_key = call(
            world,
            "cron.scheduler_preflight:_platform_key",
            Args::new([item(world, &target, &text("platform")).await?]),
        )
        .await?;
        Ok(Val::Bool(
            !contains(
                world,
                &set(world, {
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &{
                        let first_8 = connected.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let p = thing_7;
                        if !(!equal(
                            world,
                            &call(
                                world,
                                "cron.scheduler_preflight:_platform_key",
                                Args::new([p.clone()]),
                            )
                            .await?,
                            &text("local"),
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_5.push(
                            call(
                                world,
                                "cron.scheduler_preflight:_platform_key",
                                Args::new([p.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_5
                })
                .await?,
                &platform_key,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_preflight:cron_default_provider",
        cron_default_provider
    ),
    code!(
        "cron.scheduler_preflight:primary_routes_pass",
        primary_routes_pass
    ),
    code!(
        "cron.scheduler_preflight:_resolved_profile_dir",
        resolved_profile_dir
    ),
    code!(
        "cron.scheduler_preflight:_primary_route_tables_for_current_home",
        primary_route_tables_for_current_home
    ),
    code!("cron.scheduler_preflight:_primary_routes", primary_routes),
    code!(
        "cron.scheduler_preflight:SharedRouteAdapters._live_owned",
        shared_route_adapters_live_owned
    ),
    code!(
        "cron.scheduler_preflight:SharedRouteAdapters.owns",
        shared_route_adapters_owns
    ),
    code!(
        "cron.scheduler_preflight:SharedRouteAdapters.serves",
        shared_route_adapters_serves
    ),
    code!(
        "cron.scheduler_preflight:shared_route_adapters_for_current_home",
        shared_route_adapters_for_current_home
    ),
    code!(
        "cron.scheduler_preflight:cron_delivery_adapters",
        cron_delivery_adapters
    ),
    code!(
        "cron.scheduler_preflight:has_credential_platform",
        has_credential_platform
    ),
    code!(
        "cron.scheduler_preflight:shared_route_serves",
        shared_route_serves
    ),
];
