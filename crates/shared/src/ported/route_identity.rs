//! `hermes_cli.route_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.route_identity:normalize_route_base_url`
fn normalize_route_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let raw = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = base_url.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&raw).await? {
            return Ok(text(""));
        }
        if {
            let mut found_2 = false;
            let mut each_4 = Each::of(world, &raw).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let char = thing_5;
                if ordered(
                    world,
                    &call(world, "builtins:ord", Args::new([char.clone()])).await?,
                    &Val::Int(32),
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        } {
            return Ok(raw.clone());
        }
        let had_query_delimiter = Val::Bool(
            contains(
                world,
                &item(
                    world,
                    &world
                        .call(&raw, "split", Args::new([text("#"), Val::Int(1)]))
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                &text("?"),
            )
            .await?,
        );
        let mut parsed = Val::None;
        let mut scheme = Val::None;
        let mut host = Val::None;
        let mut port = Val::None;
        let mut done_6 = block(async {
            parsed = call(
                world,
                "hermes_cli.route_identity:urlsplit",
                Args::new([raw.clone()]),
            )
            .await?;
            let hostname = world.get(&parsed, "hostname").await?;
            if !(world.is_true(&world.get(&parsed, "scheme").await?).await?)
                || !world.is_true(&hostname).await?
            {
                return Ok(Flow::Return(raw.clone()));
            }
            scheme = world
                .call(
                    &world.get(&parsed, "scheme").await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if contains(world, &hostname, &text("%")).await? {
                let [part_7, part_8] = unpack(
                    world,
                    &world
                        .call(&hostname, "split", Args::new([text("%"), Val::Int(1)]))
                        .await?,
                )
                .await?;
                let address = part_7;
                let zone = part_8;
                host = {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(
                        world,
                        &world.call(&address, "lower", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str("%");
                    shown_9 += &shown(world, &zone, ' ', "").await?;
                    Val::from(shown_9)
                };
            } else {
                host = world.call(&hostname, "lower", Args::default()).await?;
            }
            port = world.get(&parsed, "port").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_6 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    return Ok(Flow::Return(raw.clone()));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let route_host = item(
            world,
            &world
                .call(
                    &world.get(&parsed, "netloc").await?,
                    "rsplit",
                    Args::new([text("@"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&route_host, "startswith", Args::new([text("[")]))
                    .await?,
            )
            .await?
            || (contains(world, &host, &text(":")).await?)
        {
            host = {
                let mut shown_11 = String::new();
                shown_11.push_str("[");
                shown_11 += &shown(world, &host, ' ', "").await?;
                shown_11.push_str("]");
                Val::from(shown_11)
            };
        }
        if !port.is_none()
            && (!contains(
                world,
                &set(
                    world,
                    vec![
                        Val::tuple([text("http"), Val::Int(80)]),
                        Val::tuple([text("https"), Val::Int(443)]),
                    ],
                )
                .await?,
                &Val::tuple([scheme.clone(), port.clone()]),
            )
            .await?)
        {
            host = {
                let mut shown_12 = String::new();
                shown_12 += &shown(world, &host, ' ', "").await?;
                shown_12.push_str(":");
                shown_12 += &shown(world, &port, ' ', "").await?;
                Val::from(shown_12)
            };
        }
        if contains(world, &world.get(&parsed, "netloc").await?, &text("@")).await? {
            host = {
                let mut shown_13 = String::new();
                shown_13 += &shown(
                    world,
                    &item(
                        world,
                        &world
                            .call(
                                &world.get(&parsed, "netloc").await?,
                                "rsplit",
                                Args::new([text("@"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_13.push_str("@");
                shown_13 += &shown(world, &host, ' ', "").await?;
                Val::from(shown_13)
            };
        }
        let mut path = world.get(&parsed, "path").await?;
        if world
            .is_true(
                &world
                    .call(&path, "endswith", Args::new([text("/")]))
                    .await?,
            )
            .await?
            && !world.is_true(&had_query_delimiter).await?
        {
            path = item(
                world,
                &path,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        let mut normalized = call(
            world,
            "hermes_cli.route_identity:urlunsplit",
            Args::new([Val::tuple([
                scheme.clone(),
                host.clone(),
                path.clone(),
                world.get(&parsed, "query").await?,
                text(""),
            ])]),
        )
        .await?;
        if world.is_true(&had_query_delimiter).await?
            && !(world.is_true(&world.get(&parsed, "query").await?).await?)
        {
            normalized = change(world, Op::Add, &normalized, &text("?")).await?;
        }
        Ok(normalized.clone())
    })
}

/// `hermes_cli.route_identity:provider_owns_route`
fn provider_owns_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let mut config = locals.take("config");
        let metadata = locals.take("metadata");
        let get_provider = world.look_up("hermes_cli.providers:get_provider").await?;
        let normalize_host_provider = world
            .look_up("hermes_cli.providers:normalize_host_provider")
            .await?;
        let normalize_provider = world
            .look_up("hermes_cli.providers:normalize_provider")
            .await?;
        let resolve_custom_provider = world
            .look_up("hermes_cli.providers:resolve_custom_provider")
            .await?;
        let resolve_user_provider = world
            .look_up("hermes_cli.providers:resolve_user_provider")
            .await?;
        let base_url_hostname = world.look_up("utils:base_url_hostname").await?;
        if config.is_none() {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            config = world
                .call(&load_config_readonly, "__call__", Args::default())
                .await?;
        }
        let host = world
            .call(
                &base_url_hostname,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = base_url.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
        if !world.is_true(&host).await? {
            return Ok(Val::None);
        }
        let raw = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = provider.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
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
                "lower",
                Args::default(),
            )
            .await?;
        let canonical = world
            .call(&normalize_provider, "__call__", Args::new([raw.clone()]))
            .await?;
        if contains(
            world,
            &Val::tuple([text("custom"), text("local")]),
            &canonical,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let cfg = if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
        {
            config.clone()
        } else {
            NewDict::default().done()
        };
        let user_pdef = {
            let first_3 = world
                .call(
                    &resolve_user_provider,
                    "__call__",
                    Args::new([raw.clone(), {
                        let first_4 = world
                            .call(&cfg, "get", Args::new([text("providers")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            NewDict::default().done()
                        }
                    }]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &resolve_custom_provider,
                        "__call__",
                        Args::new([
                            raw.clone(),
                            world
                                .call(&cfg, "get", Args::new([text("custom_providers")]))
                                .await?,
                        ]),
                    )
                    .await?
            }
        };
        if !user_pdef.is_none()
            && world
                .is_true(&world.get(&user_pdef, "base_url").await?)
                .await?
        {
            return Ok(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &base_url_hostname,
                            "__call__",
                            Args::new([world.get(&user_pdef, "base_url").await?]),
                        )
                        .await?,
                    &host,
                )
                .await?,
            ));
        }
        let pdef = world
            .call(
                &get_provider,
                "__call__",
                Args::new([canonical.clone()]).with("allow_network", Val::Bool(false)),
            )
            .await?;
        if !pdef.is_none()
            && world.is_true(&world.get(&pdef, "base_url").await?).await?
            && (equal(
                world,
                &world
                    .call(
                        &base_url_hostname,
                        "__call__",
                        Args::new([world.get(&pdef, "base_url").await?]),
                    )
                    .await?,
                &host,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if pdef.is_none() && user_pdef.is_none() {
            return Ok(Val::Bool(true));
        }
        let infer_provider_from_url = world
            .look_up("agent.model_metadata:_infer_provider_from_url")
            .await?;
        let inferred = world
            .call(
                &infer_provider_from_url,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([base_url.clone()])).await?])
                    .with("metadata", metadata.clone()),
            )
            .await?;
        if inferred.is_none() {
            return Ok(Val::None);
        }
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([canonical.clone(), raw.clone()]),
                &world
                    .call(
                        &normalize_host_provider,
                        "__call__",
                        Args::new([inferred.clone()]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.route_identity:provider_bound_base_url`
fn provider_bound_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let url = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = base_url.clone();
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
        if !world.is_true(&url).await? {
            return Ok(Val::None);
        }
        let is_actual_local_base_url = world
            .look_up("hermes_cli.auth:is_actual_local_base_url")
            .await?;
        let is_actual_route = world
            .look_up("hermes_cli.providers:is_actual_route")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &is_actual_route,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = provider.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &is_actual_local_base_url,
                            "__call__",
                            Args::new([url.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(url.clone());
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.route_identity:provider_owns_route",
                        Args::new([provider.clone(), url.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                url.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.route_identity:drop_stale_model_route`
fn drop_stale_model_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_cfg = locals.take("model_cfg");
        let provider = locals.take("provider");
        let config = locals.take("config");
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([NewDict::default().done(), Val::Bool(false)]));
        }
        let base_url = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&model_cfg, "get", Args::new([text("base_url")]))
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
            .await?;
        let owned = if world.is_true(&base_url).await? {
            call(
                world,
                "hermes_cli.route_identity:provider_owns_route",
                Args::new([provider.clone(), base_url.clone(), config.clone()]),
            )
            .await?
        } else {
            Val::Bool(false)
        };
        if world.is_true(&owned).await? {
            return Ok(Val::tuple([NewDict::default().done(), Val::Bool(false)]));
        }
        if owned.is_none() {
            return Ok(Val::tuple([NewDict::default().done(), Val::Bool(true)]));
        }
        let popped = {
            let new_2 = NewDict::default();
            let mut each_3 =
                Each::of(world, &Val::tuple([text("base_url"), text("api_mode")])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if !(!contains(
                    world,
                    &Val::tuple([Val::None, text("")]),
                    &world
                        .call(&model_cfg, "get", Args::new([k.clone()]))
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                new_2.put(
                    k.clone(),
                    world
                        .call(&model_cfg, "pop", Args::new([k.clone()]))
                        .await?,
                );
            }
            new_2.done()
        };
        Ok(Val::tuple([popped.clone(), Val::Bool(false)]))
    })
}

/// `hermes_cli.route_identity:should_clear_context_pin`
fn should_clear_context_pin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut configured_model = locals.take("configured_model");
        let active_model = locals.take("active_model");
        let configured_base_url = locals.take("configured_base_url");
        let active_base_url = locals.take("active_base_url");
        let configured_provider = locals.take("configured_provider");
        let active_provider = locals.take("active_provider");
        configured_model = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = configured_model.clone();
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
        if world.is_true(&configured_model).await?
            && (!equal(
                world,
                &configured_model,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = active_model.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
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
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_3 = block(async {
            let context_route_mismatch = world
                .look_up("agent.agent_init:_context_route_mismatch")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &context_route_mismatch,
                        "__call__",
                        Args::new([
                            configured_base_url.clone(),
                            active_base_url.clone(),
                            configured_provider.clone(),
                            active_provider.clone(),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.route_identity:should_clear_context_pin_async`
fn should_clear_context_pin_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let asyncio = world.look_up("asyncio").await?;
        world
            .wait(
                world
                    .call(
                        &asyncio,
                        "to_thread",
                        Args::new([world
                            .look_up("hermes_cli.route_identity:should_clear_context_pin")
                            .await?])
                        .all(&args_, world)
                        .await?,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.route_identity:drop_credentials_of_other_route`
fn drop_credentials_of_other_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_cfg = locals.take("model_cfg");
        let prior_model_cfg = locals.take("prior_model_cfg");
        let clear_model_endpoint_credentials = world
            .look_up("hermes_cli.config:clear_model_endpoint_credentials")
            .await?;
        let prior = if world
            .is_instance(&prior_model_cfg, &world.name("builtins:dict")?)
            .await?
        {
            prior_model_cfg.clone()
        } else {
            NewDict::default().done()
        };
        let same_route = Val::Bool(
            (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = world
                                            .call(&prior, "get", Args::new([text("provider")]))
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
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_2 = world
                                            .call(&model_cfg, "get", Args::new([text("provider")]))
                                            .await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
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
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.route_identity:normalize_route_base_url",
                        Args::new([world
                            .call(&prior, "get", Args::new([text("base_url")]))
                            .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "hermes_cli.route_identity:normalize_route_base_url",
                        Args::new([world
                            .call(&model_cfg, "get", Args::new([text("base_url")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?),
        );
        if !world.is_true(&same_route).await? {
            world
                .call(
                    &clear_model_endpoint_credentials,
                    "__call__",
                    Args::new([model_cfg.clone()]).with("clear_api_mode", Val::Bool(false)),
                )
                .await?;
        }
        Ok(model_cfg.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.route_identity:normalize_route_base_url",
        normalize_route_base_url
    ),
    code!(
        "hermes_cli.route_identity:provider_owns_route",
        provider_owns_route
    ),
    code!(
        "hermes_cli.route_identity:provider_bound_base_url",
        provider_bound_base_url
    ),
    code!(
        "hermes_cli.route_identity:drop_stale_model_route",
        drop_stale_model_route
    ),
    code!(
        "hermes_cli.route_identity:should_clear_context_pin",
        should_clear_context_pin
    ),
    code!(
        "hermes_cli.route_identity:should_clear_context_pin_async",
        should_clear_context_pin_async
    ),
    code!(
        "hermes_cli.route_identity:drop_credentials_of_other_route",
        drop_credentials_of_other_route
    ),
];
