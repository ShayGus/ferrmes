//! `hermes_cli.left_core_migration.provider_use` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.provider_use:_route_slots`
fn route_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let cron_default_provider = world
            .look_up("cron.scheduler_preflight:cron_default_provider")
            .await?;
        let config_loader = world.look_up("gateway.config_loader").await?;
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config_providers:get_compatible_custom_providers")
            .await?;
        let get_fallback_chain = Shared::of(
            world
                .look_up("hermes_cli.fallback_config:get_fallback_chain")
                .await?,
        );
        let normalize_moa_config = world
            .look_up("hermes_cli.moa_config:normalize_moa_config")
            .await?;
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg = world
                .call(
                    &config_loader,
                    "read_yaml_layers",
                    Args::new([home.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.provider_use:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    cfg = NewDict::default().done();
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
        cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            cfg.clone()
        } else {
            NewDict::default().done()
        };
        let block_ = world.closure(
            "hermes_cli.left_core_migration.provider_use:_route_slots.<locals>.block",
            &[],
            route_slots_block,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[],
        );
        let with_chain = world.closure(
            "hermes_cli.left_core_migration.provider_use:_route_slots.<locals>.with_chain",
            &[],
            route_slots_with_chain,
            vec![Param {
                name: "slot",
                kind: "",
                default: None,
            }],
            &[("get_fallback_chain", &get_fallback_chain)],
        );
        let delegation = world
            .call(
                &block_,
                "__call__",
                Args::new([world
                    .call(&cfg, "get", Args::new([text("delegation")]))
                    .await?]),
            )
            .await?;
        let mut slots = list({
            let mut all_3 = Vec::new();
            all_3.push(
                world
                    .call(
                        &block_,
                        "__call__",
                        Args::new([world.call(&cfg, "get", Args::new([text("model")])).await?]),
                    )
                    .await?,
            );
            all_3.extend(
                world
                    .items(
                        &world
                            .call(
                                &get_fallback_chain.get(),
                                "__call__",
                                Args::new([cfg.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_3.extend(
                world
                    .items(
                        &call(
                            world,
                            "builtins:map",
                            Args::new([
                                block_.clone(),
                                world
                                    .call(
                                        &world
                                            .call(
                                                &block_,
                                                "__call__",
                                                Args::new([world
                                                    .call(
                                                        &cfg,
                                                        "get",
                                                        Args::new([text("auxiliary")]),
                                                    )
                                                    .await?]),
                                            )
                                            .await?,
                                        "values",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_3.extend(
                world
                    .items(
                        &world
                            .call(&with_chain, "__call__", Args::new([delegation.clone()]))
                            .await?,
                    )
                    .await?,
            );
            all_3.push({
                let new_4 = NewDict::default();
                new_4.put(
                    text("provider"),
                    world
                        .call(&cron_default_provider, "__call__", Args::new([cfg.clone()]))
                        .await?,
                );
                new_4.done()
            });
            all_3
        });
        let mut each_5 = Each::of(
            world,
            &world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &normalize_moa_config,
                                "__call__",
                                Args::new([world
                                    .call(&cfg, "get", Args::new([text("moa")]))
                                    .await?]),
                            )
                            .await?,
                        &text("presets"),
                    )
                    .await?,
                    "values",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let preset = thing_6;
            slots = change(
                world,
                Op::Add,
                &slots,
                &list({
                    let mut all_7 = Vec::new();
                    all_7.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "builtins:map",
                                    Args::new([block_.clone(), {
                                        let first_8 = world
                                            .call(
                                                &preset,
                                                "get",
                                                Args::new([text("reference_models")]),
                                            )
                                            .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            list(vec![])
                                        }
                                    }]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_7.push(
                        world
                            .call(
                                &block_,
                                "__call__",
                                Args::new([world
                                    .call(&preset, "get", Args::new([text("aggregator")]))
                                    .await?]),
                            )
                            .await?,
                    );
                    all_7
                }),
            )
            .await?;
        }
        let mut each_9 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.left_core_migration.provider_use:_delegation_backend_routes",
                Args::new([delegation.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let route = thing_10;
            slots = change(
                world,
                Op::Add,
                &slots,
                &world
                    .call(&with_chain, "__call__", Args::new([route.clone()]))
                    .await?,
            )
            .await?;
        }
        slots = change(
            world,
            Op::Add,
            &slots,
            &list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(
                    world,
                    &world
                        .call(
                            &get_compatible_custom_providers,
                            "__call__",
                            Args::new([cfg.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let entry = thing_13;
                    all_11.push({
                        let new_14 = NewDict::default();
                        new_14.put(
                            text("base_url"),
                            world
                                .call(&entry, "get", Args::new([text("base_url")]))
                                .await?,
                        );
                        new_14.done()
                    });
                }
                all_11
            }),
        )
        .await?;
        let json = world.look_up("json").await?;
        let mut jobs = Val::None;
        let mut done_15 = block(async {
            jobs = world
                .call(
                    &world
                        .call(
                            &json,
                            "loads",
                            Args::new([world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &op(world, Op::Div, &home, &text("cron")).await?,
                                        &text("jobs.json"),
                                    )
                                    .await?,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?,
                    "get",
                    Args::new([text("jobs")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_15 {
            let error_16 = error_16.clone();
            if takes(
                world,
                &error_16,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_15 = block(async {
                    jobs = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_15? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        op(
            world,
            Op::Add,
            &slots,
            &if world
                .is_instance(&jobs, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_17 = Vec::new();
                    let mut each_18 = Each::of(world, &jobs).await?;
                    while let Some(thing_19) = each_18.next(world).await? {
                        let job = thing_19;
                        all_17.push(
                            world
                                .call(&block_, "__call__", Args::new([job.clone()]))
                                .await?,
                        );
                    }
                    all_17
                })
            } else {
                list(vec![])
            },
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.provider_use:_route_slots.<locals>.block`
fn route_slots_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                value.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.left_core_migration.provider_use:_route_slots.<locals>.with_chain`
fn route_slots_with_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slot = locals.take("slot");
        let get_fallback_chain = locals.shared("get_fallback_chain");
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push(slot.clone());
            all_1.extend(
                world
                    .items(
                        &world
                            .call(
                                &get_fallback_chain.get(),
                                "__call__",
                                Args::new([{
                                    let new_2 = NewDict::default();
                                    new_2.put(
                                        text("fallback_providers"),
                                        world
                                            .call(
                                                &slot,
                                                "get",
                                                Args::new([text("fallback_providers")]),
                                            )
                                            .await?,
                                    );
                                    new_2.done()
                                }]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.left_core_migration.provider_use:_provider_choices`
fn provider_choices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let chosen = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:_route_slots",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let slot = thing_3;
                all_1.push(
                    world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_4 = world
                                                .call(&slot, "get", Args::new([text("provider")]))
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
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        })
        .await?;
        world.call(&chosen, "add", Args::new([world.call(&world.call(&call(world, "builtins:str", Args::new([{ let first_5 = world.call(&call(world, "hermes_cli.left_core_migration.provider_use:_auth_store", Args::new([home.clone()])).await?, "get", Args::new([text("active_provider")])).await?;
if world.is_true(&first_5).await? { first_5 } else { text("") } }])).await?, "strip", Args::default()).await?, "lower", Args::default()).await?])).await?;
        op(world, Op::Sub, &chosen, &set(world, vec![text("")]).await?).await
    })
}

/// `hermes_cli.left_core_migration.provider_use:routes_at_hosts`
fn routes_at_hosts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let hosts = locals.take("hosts");
        let urls = if world.is_true(&hosts).await? {
            op(
                world,
                Op::Sub,
                &set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.provider_use:_route_slots",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let slot = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_4 = world
                                                .call(&slot, "get", Args::new([text("base_url")]))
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
                                .await?,
                        );
                    }
                    all_1
                })
                .await?,
                &set(world, vec![text("")]).await?,
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        Ok(Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &urls).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let url = thing_8;
                let mut each_9 = Each::of(world, &hosts).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let host = thing_10;
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.provider_use:_at_host",
                                Args::new([url.clone(), host.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
            }
            found_5
        }))
    })
}

/// `hermes_cli.left_core_migration.provider_use:_at_host`
fn at_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let host = locals.take("host");
        let base_url_host_matches = world.look_up("utils:base_url_host_matches").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &base_url_host_matches,
                        "__call__",
                        Args::new([url.clone(), host.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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

/// `hermes_cli.left_core_migration.provider_use:_delegation_backend_routes`
fn delegation_backend_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delegation = locals.take("delegation");
        let backends = world
            .call(&delegation, "get", Args::new([text("backends")]))
            .await?;
        let blocks = if world
            .is_instance(&backends, &world.name("builtins:dict")?)
            .await?
        {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&backends, "values", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let b = thing_3;
                    if !(world.is_instance(&b, &world.name("builtins:dict")?).await?) {
                        continue;
                    }
                    all_1.push(b.clone());
                }
                all_1
            })
        } else {
            list(vec![])
        };
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &blocks).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let b = thing_6;
                if !(world
                    .is_instance(
                        &world.call(&b, "get", Args::new([text("options")])).await?,
                        &world.name("builtins:list")?,
                    )
                    .await?)
                {
                    continue;
                }
                let mut each_7 = Each::of(world, &item(world, &b, &text("options")).await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let o = thing_8;
                    if !(world.is_instance(&o, &world.name("builtins:dict")?).await?) {
                        continue;
                    }
                    all_4.push(o.clone());
                }
            }
            all_4
        }))
    })
}

/// `hermes_cli.left_core_migration.provider_use:providers_selected`
fn providers_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let names = locals.take("names");
        let process_env = locals.take("process_env");
        let mut chosen = op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.left_core_migration.provider_use:_provider_choices",
                Args::new([home.clone()]),
            )
            .await?,
            &set(
                world,
                vec![
                    world
                        .call(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.provider_use:_home_env",
                                Args::new([home.clone(), text("HERMES_INFERENCE_PROVIDER")])
                                    .with("process_env", process_env.clone()),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                ],
            )
            .await?,
        )
        .await?;
        chosen = change(
            world,
            Op::And,
            &chosen,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &names).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let name = thing_3;
                    all_1.push(world.call(&name, "lower", Args::default()).await?);
                }
                all_1
            })
            .await?,
        )
        .await?;
        Ok(if world.is_true(&chosen).await? {
            set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &chosen).await?;
while let Some(thing_6) = each_5.next(world).await? {
let name = thing_6;
if !(!(world.is_true(&call(world, "hermes_cli.left_core_migration.provider_use:_names_custom_endpoint", Args::new([home.clone(), name.clone()])).await?).await?)) { continue; }
all_4.push(name.clone());
}
all_4 }).await?
        } else {
            chosen.clone()
        })
    })
}

/// `hermes_cli.left_core_migration.provider_use:_names_custom_endpoint`
fn names_custom_endpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let named_custom_provider_config_path = world
            .look_up("hermes_cli.runtime_provider_custom:named_custom_provider_config_path")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(
                        &named_custom_provider_config_path,
                        "__call__",
                        Args::new([
                            name.clone(),
                            world
                                .call(
                                    &config_loader,
                                    "read_yaml_layers",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?
                    .is_none(),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.provider_use:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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

/// `hermes_cli.left_core_migration.provider_use:copilot_in_use`
fn copilot_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "hermes_cli.left_core_migration.provider_use:providers_selected",
                Args::new([
                    home.clone(),
                    op(
                        world,
                        Op::Add,
                        &world
                            .look_up("hermes_cli.left_core_migration.provider_use:_COPILOT_API")
                            .await?,
                        &world
                            .look_up("hermes_cli.left_core_migration.provider_use:_COPILOT_ACP")
                            .await?,
                    )
                    .await?,
                ])
                .with("process_env", process_env.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.provider_use:_main_model_cfg`
fn main_model_cfg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg = world
                .call(
                    &config_loader,
                    "read_yaml_layers",
                    Args::new([home.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.provider_use:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    cfg = NewDict::default().done();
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
        let model_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&cfg, "get", Args::new([text("model")])).await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
            {
                model_cfg.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.left_core_migration.provider_use:_configured_main_route`
fn configured_main_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        let env_provider = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.provider_use:_home_env",
                            Args::new([home.clone(), text("HERMES_INFERENCE_PROVIDER")])
                                .with("process_env", process_env.clone()),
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
        if world.is_true(&env_provider).await?
            && (!equal(world, &env_provider, &text("auto")).await?)
        {
            return Ok(Val::Bool(true));
        }
        let model_cfg = call(
            world,
            "hermes_cli.left_core_migration.provider_use:_main_model_cfg",
            Args::new([home.clone()]),
        )
        .await?;
        let cfg_provider = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&model_cfg, "get", Args::new([text("provider")]))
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
            .await?;
        if world.is_true(&cfg_provider).await?
            && (!equal(world, &cfg_provider, &text("auto")).await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(&model_cfg, "get", Args::new([text("base_url")]))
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
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.provider_use:_openrouter_pool_configured`
fn openrouter_pool_configured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let has_usable_secret = world.look_up("hermes_cli.auth:has_usable_secret").await?;
        let pool = world
            .call(
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:_auth_store",
                    Args::new([home.clone()]),
                )
                .await?,
                "get",
                Args::new([text("credential_pool")]),
            )
            .await?;
        let rows = if world
            .is_instance(&pool, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&pool, "get", Args::new([text("openrouter")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&rows, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &rows).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                if world
                    .is_instance(&row, &world.name("builtins:dict")?)
                    .await?
                    && {
                        let mut found_5 = false;
                        let mut each_7 = Each::of(
                            world,
                            &Val::tuple([text("api_key"), text("access_token"), text("agent_key")]),
                        )
                        .await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let k = thing_8;
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &has_usable_secret,
                                            "__call__",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_9 = world
                                                        .call(&row, "get", Args::new([k.clone()]))
                                                        .await?;
                                                    if world.is_true(&first_9).await? {
                                                        first_9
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
                            {
                                found_5 = true;
                                break 'search_6;
                            }
                        }
                        found_5
                    }
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.left_core_migration.provider_use:google_in_use`
fn google_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:providers_selected",
                    Args::new([
                        home.clone(),
                        world
                            .look_up(
                                "hermes_cli.left_core_migration.provider_use:_GOOGLE_PROVIDERS",
                            )
                            .await?,
                    ])
                    .with("process_env", process_env.clone()),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let is_native_gemini_base_url = world
            .look_up("agent.gemini_urls:is_native_gemini_base_url")
            .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:_route_slots",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let slot = thing_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &is_native_gemini_base_url,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_5 = world
                                            .call(&slot, "get", Args::new([text("base_url")]))
                                            .await?;
                                        if world.is_true(&first_5).await? {
                                            first_5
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
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:_configured_main_route",
                    Args::new([home.clone()]).with("process_env", process_env.clone()),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.provider_use:_openrouter_pool_configured",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let has_usable_secret = world.look_up("hermes_cli.auth:has_usable_secret").await?;
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(
                world,
                &world
                    .look_up(
                        "hermes_cli.left_core_migration.provider_use:_GOOGLE_PREEMPTING_ENV_KEYS",
                    )
                    .await?,
            )
            .await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let var = thing_9;
                if world
                    .is_true(
                        &world
                            .call(
                                &has_usable_secret,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "hermes_cli.left_core_migration.provider_use:_home_env",
                                    Args::new([home.clone(), var.clone()])
                                        .with("process_env", process_env.clone()),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_10 = false;
            let mut each_12 = Each::of(
                world,
                &Val::tuple([text("GOOGLE_API_KEY"), text("GEMINI_API_KEY")]),
            )
            .await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let var = thing_13;
                if world
                    .is_true(
                        &world
                            .call(
                                &has_usable_secret,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "hermes_cli.left_core_migration.provider_use:_home_env",
                                    Args::new([home.clone(), var.clone()])
                                        .with("process_env", process_env.clone()),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_10 = true;
                    break 'search_11;
                }
            }
            found_10
        }))
    })
}

/// `hermes_cli.left_core_migration.provider_use:copilot_relogin_notice`
fn copilot_relogin_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.provider_use:providers_selected",
                    Args::new([
                        home.clone(),
                        world
                            .look_up("hermes_cli.left_core_migration.provider_use:_COPILOT_API")
                            .await?,
                    ])
                    .with("process_env", process_env.clone()),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    text("COPILOT_GITHUB_TOKEN"),
                    text("GH_TOKEN"),
                    text("GITHUB_TOKEN"),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.provider_use:_home_env",
                            Args::new([home.clone(), name.clone()])
                                .with("process_env", process_env.clone()),
                        )
                        .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(text(""));
        }
        let store = call(
            world,
            "hermes_cli.left_core_migration.provider_use:_auth_store",
            Args::new([home.clone()]),
        )
        .await?;
        let pool = world
            .call(&store, "get", Args::new([text("credential_pool")]))
            .await?;
        let rows = if world
            .is_instance(&pool, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&pool, "get", Args::new([text("copilot")]))
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&rows, &world.name("builtins:list")?)
            .await?
            && {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &rows).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let row = thing_8;
                    if world
                        .is_instance(&row, &world.name("builtins:dict")?)
                        .await?
                        && (equal(
                            world,
                            &item(
                                world,
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_9 = world
                                                    .call(&row, "get", Args::new([text("source")]))
                                                    .await?;
                                                if world.is_true(&first_9).await? {
                                                    first_9
                                                } else {
                                                    text("")
                                                }
                                            }]),
                                        )
                                        .await?,
                                        "split",
                                        Args::new([text(":"), Val::Int(1)]),
                                    )
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            &text("manual"),
                        )
                        .await?)
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }
        {
            return Ok(text(""));
        }
        let providers = world
            .call(&store, "get", Args::new([text("providers")]))
            .await?;
        if world
            .is_instance(&providers, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world
                        .call(&providers, "get", Args::new([text("copilot")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            && world
                .is_true(&item(world, &providers, &text("copilot")).await?)
                .await?
        {
            return Ok(text(""));
        }
        Ok(text(
            "This profile's Copilot login came from `gh auth token` or the GitHub/Copilot CLI, which the plugin no longer reads: run `hermes auth add copilot` to sign in.",
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.provider_use:_route_slots",
        route_slots
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_provider_choices",
        provider_choices
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:routes_at_hosts",
        routes_at_hosts
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_at_host",
        at_host
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_delegation_backend_routes",
        delegation_backend_routes
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:providers_selected",
        providers_selected
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_names_custom_endpoint",
        names_custom_endpoint
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:copilot_in_use",
        copilot_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_main_model_cfg",
        main_model_cfg
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_configured_main_route",
        configured_main_route
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:_openrouter_pool_configured",
        openrouter_pool_configured
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:google_in_use",
        google_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.provider_use:copilot_relogin_notice",
        copilot_relogin_notice
    ),
];
